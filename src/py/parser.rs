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

    #[test]
    fn simple_hello_world() -> Result<(), PyParserError> {
        let source = trim_indent(
            r#"
            def hello_world():
                print("Hello, World!")
        "#,
        );
        let functions = process_python_code(&source, None)?;

        let func = functions.first().expect("No function found");
        assert_eq!(func.name, "hello_world".to_owned());
        assert!(func.decorators.is_empty());
        assert!(func.arguments.is_empty());

        Ok(())
    }

    #[test]
    fn simple_hello_world_with_args() -> Result<(), PyParserError> {
        let source = trim_indent(
            r#"
            def hello_world(arg1, arg2, arg3):
                print("Hello, World!")
        "#,
        );
        let functions = process_python_code(&source, None)?;

        let func = functions.first().expect("No function found");
        assert_eq!(func.name, "hello_world".to_owned());
        assert!(func.decorators.is_empty());
        assert_eq!(func.arguments.len(), 3);

        Ok(())
    }

    #[test]
    fn decorated_hello_world() -> Result<(), PyParserError> {
        let source = trim_indent(
            r#"
            @exec_task(immediate_run=True, display_name="Hello...")
            def hello_world():
                print("Hello, World!")
        "#,
        );
        let functions = process_python_code(&source, None)?;

        let func = functions.first().expect("No function found");
        assert_eq!(func.name, "hello_world".to_owned());
        assert!(func.arguments.is_empty());

        let dec = func.decorators.first().expect("No decorator found");
        assert_eq!(dec.name, "exec_task".to_owned());

        assert_eq!(dec.args[0].key, Some("immediate_run".to_owned()));
        assert_eq!(dec.args[0].value, Constant::Bool(true));

        assert_eq!(dec.args[1].key, Some("display_name".to_owned()));
        assert_eq!(dec.args[1].value, Constant::Str("Hello...".to_owned()));

        Ok(())
    }

    fn trim_indent(source: &str) -> String {
        let min_indent = source
            .lines()
            .filter(|line| !line.trim_start().is_empty())
            .take(1)
            .map(|line| line.chars().take_while(|c| *c == ' ' || *c == '\t').count())
            .next()
            .unwrap_or(0);

        source
            .lines()
            .filter(|line| !line.trim_start().is_empty())
            .map(|line| line.chars().skip(min_indent).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }
}
