use crate::py::builder::PyFuncReprBuilder;
use crate::py::filter::PyFuncFilter;
use crate::py::types::{DecoratorArgument, PyArgumentSpec, PyFuncRepr};
use rustpython_parser::ast::{ArgWithDefault, Constant, Expr, ExprCall, Stmt, StmtFunctionDef};
use rustpython_parser::{Parse, ParseError, ast};
use std::str::FromStr;
use thiserror::Error;
use tracing::{debug_span, warn};

#[derive(Error, Debug)]
pub(crate) enum PyParserError {
    #[error("Unknown decorator type: {0:?}")]
    UnknownDecoratorType(Expr),
    #[error("Unknown expression type: {0:?}")]
    UnknownExpressionType(Expr),
    #[error("RustPython's parser error: {0}")]
    RustPythonParseError(ParseError),
}

impl From<ParseError> for PyParserError {
    fn from(value: ParseError) -> Self {
        Self::RustPythonParseError(value)
    }
}

pub(crate) fn process_python_code(
    source: &str,
    filter: Option<&&PyFuncFilter>,
) -> Result<Vec<PyFuncRepr>, PyParserError> {
    let functions = ast::Suite::parse(source, "<embedded>")?
        .into_iter()
        .filter_map(extract_function_def)
        .filter(|def| filter.map_or(true, |f| f.matches(def)))
        .map(process_function)
        .collect();
    Ok(functions)
}

fn extract_function_def(stmt: Stmt) -> Option<StmtFunctionDef> {
    if let Stmt::FunctionDef(func) = stmt {
        Some(func)
    } else {
        None
    }
}

fn process_function(function: StmtFunctionDef) -> PyFuncRepr {
    let _span = debug_span!("", fn = %function.name).entered();

    let mut pyfunc_builder = PyFuncReprBuilder::new();
    pyfunc_builder.name(function.name);

    process_decorators(&mut pyfunc_builder, function.decorator_list);
    process_arguments(&mut pyfunc_builder, function.args.args);

    pyfunc_builder.build()
}

fn process_decorators(builder: &mut PyFuncReprBuilder, decorators: Vec<Expr>) {
    for decorator in decorators {
        match decorator {
            Expr::Call(call) => process_decorator_call(builder, call),
            Expr::Name(dec) => builder.decorator(dec.id, Vec::new()),
            _ => {
                warn!("Unknown decorator type: {decorator:?}");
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

fn process_arguments(builder: &mut PyFuncReprBuilder, args: Vec<ArgWithDefault>) {
    for arg in args {
        if let Some(expr) = arg.default {
            match *expr {
                Expr::List(listexpr) => {
                    let list = listexpr
                        .elts
                        .into_iter()
                        .map(convert_expr_to_constant)
                        .map(PyArgumentSpec::from)
                        .collect::<Vec<_>>();
                    builder.argument(arg.def.arg, PyArgumentSpec::List(Some(list)));
                }
                Expr::Constant(expr) => {
                    builder.argument(arg.def.arg, expr.value.into());
                }
                _ => unreachable!("unsupported expression type: {expr:?}"),
            }
        } else {
            if let Some(expr) = arg.def.annotation {
                if let Expr::Name(name) = *expr {
                    builder.argument(
                        arg.def.arg,
                        PyArgumentSpec::from_str(name.id.as_str()).expect("unknown PyType!"),
                    );
                }
            } else {
                builder.argument(arg.def.arg, PyArgumentSpec::Dynamic)
            }
        }
    }
}

fn convert_expr_to_constant(expr: Expr) -> Constant {
    if let Expr::Constant(c) = expr {
        c.value
    } else {
        unreachable!("unsupported expression type: {expr:?}");
        // Err(PyParserError::UnknownExpressionType(expr))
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
