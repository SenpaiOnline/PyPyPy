use crate::py::builder::PyFuncReprBuilder;
use crate::py::filter::PyFuncFilter;
use crate::py::types::{DecoratorArgument, PyArgumentSpec, PyFuncRepr};
use rustpython_parser::ast::{ArgWithDefault, Constant, Expr, ExprCall, Stmt, StmtFunctionDef};
use rustpython_parser::{Parse, ast};
use std::str::FromStr;
use thiserror::Error;
use tracing::{debug_span, error, warn};

#[derive(Error, Debug)]
pub(crate) enum PyParserError {
    #[error("Unknown expression: {0:?}")]
    UnexpectedExpression(Expr),
    #[error("Unknown spec: {0}")]
    UnexpectedSpec(String),
    #[error(transparent)]
    RustPythonParseError(#[from] rustpython_parser::ParseError),
}

pub(crate) fn process_python_code(
    source: &str,
    filter: Option<&PyFuncFilter>,
) -> Result<Vec<PyFuncRepr>, PyParserError> {
    let functions = ast::Suite::parse(source, "<embedded>")?
        .into_iter()
        .filter_map(|stmt| match stmt {
            Stmt::FunctionDef(func) => Some(func),
            _ => None,
        })
        .filter(|def| filter.is_none_or(|f| f.matches(def)))
        .map(process_function)
        .filter_map(|result| match result {
            Ok(f) => Some(f),
            Err(e) => {
                error!("Failed to process function: {e:?}");
                None
            }
        })
        .collect();
    Ok(functions)
}

fn process_function(function: StmtFunctionDef) -> Result<PyFuncRepr, PyParserError> {
    let _span = debug_span!("", fn = %function.name).entered();

    let mut pyfunc_builder = PyFuncReprBuilder::new();
    pyfunc_builder.name(function.name);

    process_decorators(&mut pyfunc_builder, function.decorator_list);
    process_arguments(&mut pyfunc_builder, function.args.args)?;

    Ok(pyfunc_builder.build())
}

fn process_decorators(builder: &mut PyFuncReprBuilder, decorators: Vec<Expr>) {
    for decorator in decorators {
        match decorator {
            Expr::Call(call) => process_decorator_call(builder, call),
            Expr::Name(dec) => builder.decorator(dec.id, Vec::new()),
            _ => {
                warn!("Unknown decorator type: {decorator:?}");
                continue;
            }
        }
    }
}

fn process_decorator_call(builder: &mut PyFuncReprBuilder, call: ExprCall) {
    if let Expr::Name(dec) = *call.func {
        let args = call
            .keywords
            .into_iter()
            .map(|kw| DecoratorArgument {
                key: kw.arg.map(|it| it.into()),
                value: extract_constant_value(kw.value),
            })
            .collect();

        builder.decorator(dec.id, args)
    } else {
        warn!("Decorator not callable");
    }
}

fn extract_constant_value(expr: Expr) -> Constant {
    match expr {
        Expr::Constant(c) => c.value,
        Expr::Name(name) => Constant::Str(name.id.into()),
        _ => {
            warn!("Unsupported expression type: {expr:?}");
            Constant::None
        }
    }
}

fn parse_default_value(expr: Expr) -> Result<PyArgumentSpec, PyParserError> {
    match expr {
        Expr::List(listexpr) => {
            let list = listexpr
                .elts
                .into_iter()
                .map(extract_constant_from_expr)
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .map(PyArgumentSpec::from)
                .collect();
            Ok(PyArgumentSpec::List(Some(list)))
        }
        Expr::Constant(c) => Ok(c.value.into()),
        unsupported => Err(PyParserError::UnexpectedExpression(unsupported)),
    }
}

fn parse_type_annotation(expr: Expr) -> Result<PyArgumentSpec, PyParserError> {
    match expr {
        Expr::Name(name) => PyArgumentSpec::from_str(&name.id),
        _ => Ok(PyArgumentSpec::Dynamic),
    }
}

fn process_arguments(
    builder: &mut PyFuncReprBuilder,
    args: Vec<ArgWithDefault>,
) -> Result<(), PyParserError> {
    for arg in args {
        let spec = match (arg.default, arg.def.annotation) {
            (Some(default_expr), _) => parse_default_value(*default_expr),
            (None, Some(annotation)) => parse_type_annotation(*annotation),
            (None, None) => Ok(PyArgumentSpec::Dynamic),
        };

        builder.argument(arg.def.arg, spec?);
    }
    Ok(())
}

fn extract_constant_from_expr(expr: Expr) -> Result<Constant, PyParserError> {
    match expr {
        Expr::Constant(c) => Ok(c.value),
        unsupported => Err(PyParserError::UnexpectedExpression(unsupported)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use rstest::rstest;

    #[rstest]
    #[case::no_args("def hello_world(): pass", 0)]
    #[case::with_args("def hello_world(arg1, arg2, arg3): pass", 3)]
    fn simple_function_parsing(
        #[case] source_code: &str,
        #[case] expected_arg_count: usize,
    ) -> anyhow::Result<()> {
        let source = textwrap::dedent(source_code);
        let functions = process_python_code(&source, None)?;

        let func = functions.first().context("No function found")?;
        assert_eq!(func.name, "hello_world");
        assert!(func.decorators.is_empty());
        assert_eq!(func.arguments.len(), expected_arg_count);

        Ok(())
    }

    #[rstest]
    #[case::immediate_run(0, Some("immediate_run"), Constant::Bool(true))]
    #[case::display_name(1, Some("display_name"), Constant::Str("Hello...".to_string()))]
    fn decorated_hello_world(
        #[case] index: usize,
        #[case] expected_key: Option<&str>,
        #[case] expected_value: Constant,
    ) -> anyhow::Result<()> {
        let source = textwrap::dedent(
            r#"
            @exec_task(immediate_run=True, display_name="Hello...")
            def hello_world():
                print("Hello, World!")
        "#,
        );
        let functions = process_python_code(&source, None)?;
        let func = functions.first().context("No function found")?;
        let dec = func.decorators.first().context("No decorator found")?;

        let arg = dec
            .args
            .get(index)
            .context(format!("Argument at index {index} not found"))?;

        assert_eq!(arg.key.as_deref(), expected_key);
        assert_eq!(arg.value, expected_value);

        Ok(())
    }

    #[rstest]
    #[case::name_str("name", PyArgumentSpec::Str(None))]
    #[case::age_int("age", PyArgumentSpec::Int(None))]
    #[case::active_bool("active", PyArgumentSpec::Bool(Some(true)))]
    fn function_with_typed_arguments(
        #[case] arg_name: &str,
        #[case] expected_spec: PyArgumentSpec,
    ) -> anyhow::Result<()> {
        let source = textwrap::dedent(
            r#"
            def greet(name: str, age: int, active: bool = True):
                print(f"Hello {name}, age {age}")
        "#,
        );
        let functions = process_python_code(&source, None)?;
        let func = functions.first().context("No function found")?;

        let arg = func
            .arguments
            .iter()
            .find(|a| a.name == arg_name)
            .context(format!("Argument '{arg_name}' not found"))?;

        assert_eq!(arg.spec, expected_spec);

        Ok(())
    }

    #[rstest]
    #[case("x", PyArgumentSpec::Int(Some(42.into())))]
    #[case("y", PyArgumentSpec::Float(Some(3.14)))]
    #[case("name", PyArgumentSpec::Str(Some("test".to_string())))]
    fn function_with_default_values(
        #[case] arg_name: &str,
        #[case] expected_spec: PyArgumentSpec,
    ) -> anyhow::Result<()> {
        let source = textwrap::dedent(
            r#"
            def calculate(x: int = 42, y: float = 3.14, name: str = "test"):
                return x + y
        "#,
        );
        let functions = process_python_code(&source, None)?;
        let func = functions.first().context("No function found")?;

        let arg = func
            .arguments
            .iter()
            .find(|a| a.name == arg_name)
            .context(format!("Argument '{arg_name}' not found"))?;

        assert_eq!(arg.spec, expected_spec);

        Ok(())
    }

    #[rstest]
    fn multiple_functions_in_module() -> anyhow::Result<()> {
        let source = textwrap::dedent(
            r#"
            def first_function():
                pass

            def second_function(arg1: str):
                pass

            @exec_task
            def third_function():
                pass
        "#,
        );
        let functions = process_python_code(&source, None)?;
        let function_names = functions
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>();

        assert_eq!(
            function_names,
            vec!["first_function", "second_function", "third_function"]
        );

        Ok(())
    }
}
