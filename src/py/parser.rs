use crate::py::builder::PyFuncReprBuilder;
use crate::py::filter::PyFuncFilter;
use crate::py::types::{
    DecoratorArgument, PyArgumentSpec, PyFuncRepr, infer_list_element_spec,
};
use rustpython_parser::ast::{Arguments, Constant, Expr, ExprCall, Operator, Stmt, UnaryOp};
use rustpython_parser::{Parse, ast};
use std::error::Error;
use std::fmt;
use std::ops::Neg;
use std::path::PathBuf;
use std::str::FromStr;
use tracing::{debug_span, warn};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PyParserError {
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) message: String,
}

impl fmt::Display for PyParserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}:{}: {}", self.line, self.column, self.message)
    }
}

impl Error for PyParserError {}

impl PyParserError {
    fn from_parse_error(source: &str, err: rustpython_parser::ParseError) -> Self {
        let byte_offset = (u32::from(err.offset) as usize).min(source.len());
        let prefix = &source[..source.floor_char_boundary(byte_offset)];
        let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
        let line_start = prefix.rfind('\n').map_or(0, |idx| idx + 1);
        let column = prefix[line_start..].chars().count() + 1;
        Self {
            line,
            column,
            message: err.error.to_string(),
        }
    }
}

pub(crate) fn process_python_code(
    source: &str,
    filter: Option<&PyFuncFilter>,
) -> Result<Vec<PyFuncRepr>, PyParserError> {
    let functions = ast::Suite::parse(source, "<embedded>")
        .map_err(|err| PyParserError::from_parse_error(source, err))?
        .into_iter()
        .filter_map(|stmt| match stmt {
            Stmt::FunctionDef(func) => Some((func.name, func.decorator_list, func.args)),
            Stmt::AsyncFunctionDef(func) => Some((func.name, func.decorator_list, func.args)),
            _ => None,
        })
        .filter(|(name, decorators, _)| filter.is_none_or(|f| f.matches_parts(name, decorators)))
        .map(|(name, decorators, args)| process_function(name.into(), decorators, *args))
        .collect();
    Ok(functions)
}

fn process_function(
    name: String,
    decorator_list: Vec<Expr>,
    args: Arguments,
) -> PyFuncRepr {
    let _span = debug_span!("", fn = %name).entered();

    let mut pyfunc_builder = PyFuncReprBuilder::new();
    pyfunc_builder.name(name);

    process_decorators(&mut pyfunc_builder, decorator_list);
    process_arguments(&mut pyfunc_builder, args);

    pyfunc_builder.build()
}

fn process_decorators(builder: &mut PyFuncReprBuilder, decorators: Vec<Expr>) {
    for decorator in decorators {
        match decorator {
            Expr::Call(call) => process_decorator_call(builder, call),
            other => {
                if let Some(name) = extract_qualname(&other) {
                    let short = name.rsplit('.').next().unwrap_or(&name);
                    builder.decorator(short, Vec::new());
                } else {
                    warn!("Unsupported decorator expression: {other:?}");
                }
            }
        }
    }
}

fn process_decorator_call(builder: &mut PyFuncReprBuilder, call: ExprCall) {
    let Some(full_name) = extract_qualname(&call.func) else {
        warn!("Decorator call target is not a name or attribute");
        return;
    };
    let short_name = full_name.rsplit('.').next().unwrap_or(&full_name);

    let mut args: Vec<DecoratorArgument> = call
        .args
        .into_iter()
        .map(|pos_arg| DecoratorArgument {
            key: None,
            value: extract_decorator_constant(pos_arg),
        })
        .collect();

    args.extend(call.keywords.into_iter().map(|kw| DecoratorArgument {
        key: kw.arg.map(Into::into),
        value: extract_decorator_constant(kw.value),
    }));

    builder.decorator(short_name, args);
}

fn extract_qualname(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Name(name) => Some(name.id.as_str().to_owned()),
        Expr::Attribute(attr) => {
            let prefix = extract_qualname(&attr.value)?;
            Some(format!("{prefix}.{}", attr.attr))
        }
        _ => None,
    }
}

fn extract_decorator_constant(expr: Expr) -> Constant {
    match extract_literal_constant(&expr) {
        Some(c) => c,
        None => match expr {
            Expr::Name(name) => Constant::Str(name.id.into()),
            other => {
                warn!("Unsupported decorator argument expression: {other:?}");
                Constant::None
            }
        },
    }
}

fn process_arguments(builder: &mut PyFuncReprBuilder, args: Arguments) {
    let all_args = args
        .posonlyargs
        .into_iter()
        .chain(args.args)
        .chain(args.kwonlyargs);

    for arg in all_args {
        builder.argument(arg.def.arg, resolve_argument_spec(arg.def.annotation, arg.default));
    }
}

fn resolve_argument_spec(
    annotation: Option<Box<Expr>>,
    default: Option<Box<Expr>>,
) -> PyArgumentSpec {
    match (annotation, default) {
        (Some(ann), None) => parse_type_annotation(&ann),
        (None, Some(def)) => parse_default_value(&def).unwrap_or_else(|| {
            warn!("Unsupported default value expression, falling back to dynamic input");
            PyArgumentSpec::Dynamic
        }),
        (Some(ann), Some(def)) => {
            let ann_spec = parse_type_annotation(&ann);
            if is_none_expr(&def) {
                return PyArgumentSpec::optional(ann_spec, true);
            }
            match parse_default_value(&def) {
                Some(def_spec) => ann_spec.with_default(def_spec),
                None => {
                    warn!("Unsupported default expression on annotated argument, keeping annotation");
                    ann_spec
                }
            }
        }
        (None, None) => PyArgumentSpec::Dynamic,
    }
}

fn parse_type_annotation(expr: &Expr) -> PyArgumentSpec {
    match expr {
        Expr::Name(name) => PyArgumentSpec::from_str(&name.id).unwrap(),
        Expr::Attribute(_) => {
            if let Some(qual) = extract_qualname(expr) {
                if qual.eq_ignore_ascii_case("pathlib.path") || qual.ends_with(".FilePath") {
                    if qual.ends_with(".FilePath") {
                        return PyArgumentSpec::FilePath(None);
                    }
                    return PyArgumentSpec::PathlibPath(None);
                }
                if qual.ends_with(".DirPath") {
                    return PyArgumentSpec::DirPath(None);
                }
                if qual.ends_with(".Any") {
                    return PyArgumentSpec::Dynamic;
                }
                PyArgumentSpec::from_str(&qual).unwrap()
            } else {
                PyArgumentSpec::Dynamic
            }
        }
        Expr::Subscript(sub) => {
            let Some(base_full) = extract_qualname(&sub.value) else {
                return PyArgumentSpec::Dynamic;
            };
            let base = base_full.rsplit('.').next().unwrap_or(&base_full);
            match base.to_lowercase().as_str() {
                "list" | "sequence" | "iterable" | "set" => {
                    let elem = parse_type_annotation(&sub.slice);
                    PyArgumentSpec::list_of(elem, None)
                }
                "tuple" => {
                    let elem = match &*sub.slice {
                        Expr::Tuple(t) => t
                            .elts
                            .first()
                            .map_or(PyArgumentSpec::Dynamic, parse_type_annotation),
                        single => parse_type_annotation(single),
                    };
                    PyArgumentSpec::list_of(elem, None)
                }
                "optional" => PyArgumentSpec::optional(parse_type_annotation(&sub.slice), false),
                "union" => parse_union_slice(&sub.slice),
                _ => PyArgumentSpec::Dynamic,
            }
        }
        Expr::BinOp(binop) if matches!(binop.op, Operator::BitOr) => {
            if is_none_expr(&binop.left) && !is_none_expr(&binop.right) {
                PyArgumentSpec::optional(parse_type_annotation(&binop.right), false)
            } else if is_none_expr(&binop.right) && !is_none_expr(&binop.left) {
                PyArgumentSpec::optional(parse_type_annotation(&binop.left), false)
            } else {
                PyArgumentSpec::Dynamic
            }
        }
        _ => PyArgumentSpec::Dynamic,
    }
}

fn parse_union_slice(slice: &Expr) -> PyArgumentSpec {
    if let Expr::Tuple(tuple) = slice
        && tuple.elts.len() == 2
    {
        if is_none_expr(&tuple.elts[0]) && !is_none_expr(&tuple.elts[1]) {
            return PyArgumentSpec::optional(parse_type_annotation(&tuple.elts[1]), false);
        }
        if is_none_expr(&tuple.elts[1]) && !is_none_expr(&tuple.elts[0]) {
            return PyArgumentSpec::optional(parse_type_annotation(&tuple.elts[0]), false);
        }
    }
    PyArgumentSpec::Dynamic
}

fn is_none_expr(expr: &Expr) -> bool {
    match expr {
        Expr::Constant(c) => matches!(c.value, Constant::None),
        Expr::Name(name) => name.id.as_str() == "None",
        _ => false,
    }
}

fn parse_default_value(expr: &Expr) -> Option<PyArgumentSpec> {
    if let Some(constant) = extract_literal_constant(expr) {
        return Some(constant.into());
    }

    match expr {
        Expr::List(list) => parse_default_sequence(&list.elts),
        Expr::Tuple(tuple) => parse_default_sequence(&tuple.elts),
        Expr::Call(call) => {
            let name = extract_qualname(&call.func)?;
            let short = name.rsplit('.').next().unwrap_or(&name);
            if short == "Path"
                && let Some(first) = call.args.first()
                && let Some(Constant::Str(s)) = extract_literal_constant(first)
            {
                return Some(PyArgumentSpec::PathlibPath(Some(PathBuf::from(s))));
            }
            None
        }
        _ => None,
    }
}

fn parse_default_sequence(elts: &[Expr]) -> Option<PyArgumentSpec> {
    let items: Vec<PyArgumentSpec> = elts
        .iter()
        .map(parse_default_value)
        .collect::<Option<Vec<_>>>()?;
    let elem = infer_list_element_spec(&items);
    Some(PyArgumentSpec::list_of(elem, Some(items)))
}

fn extract_literal_constant(expr: &Expr) -> Option<Constant> {
    match expr {
        Expr::Constant(c) => Some(c.value.clone()),
        Expr::UnaryOp(unary) => {
            let inner = extract_literal_constant(&unary.operand)?;
            match (unary.op, inner) {
                (UnaryOp::UAdd, Constant::Int(i)) => Some(Constant::Int(i)),
                (UnaryOp::USub, Constant::Int(i)) => Some(Constant::Int(i.neg())),
                (UnaryOp::UAdd, Constant::Float(f)) => Some(Constant::Float(f)),
                (UnaryOp::USub, Constant::Float(f)) => Some(Constant::Float(-f)),
                (UnaryOp::USub, Constant::Complex { real, imag }) => Some(Constant::Complex {
                    real: -real,
                    imag: -imag,
                }),
                _ => None,
            }
        }
        Expr::BinOp(binop) if matches!(binop.op, Operator::Add | Operator::Sub) => {
            let left = extract_literal_constant(&binop.left)?;
            let right = extract_literal_constant(&binop.right)?;
            let real = constant_as_f64(&left)?;
            let Constant::Complex {
                real: r2,
                imag: imag2,
            } = right
            else {
                return None;
            };
            let sign = if matches!(binop.op, Operator::Sub) {
                -1.0
            } else {
                1.0
            };
            Some(Constant::Complex {
                real: real + sign * r2,
                imag: sign * imag2,
            })
        }
        _ => None,
    }
}

fn constant_as_f64(c: &Constant) -> Option<f64> {
    match c {
        Constant::Float(f) => Some(*f),
        Constant::Int(i) => i.to_string().parse().ok(),
        _ => None,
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
    #[case::posonly_and_kwonly("def hello_world(a, /, b, *, c=1): pass", 3)]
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
    #[case::display_name(1, Some("display_name"), Constant::Str("Hello...".to_owned()))]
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
        assert_eq!(func.display_name(), "Hello...");
        assert!(func.is_immediate_run());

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
    #[case("x", PyArgumentSpec::Int(Some((-42).into())))]
    #[case("y", PyArgumentSpec::Float(Some(-2.75)))]
    #[case("name", PyArgumentSpec::Str(Some("test".to_owned())))]
    fn function_with_default_values(
        #[case] arg_name: &str,
        #[case] expected_spec: PyArgumentSpec,
    ) -> anyhow::Result<()> {
        let source = textwrap::dedent(
            r#"
            def calculate(x: int = -42, y: float = -2.75, name: str = "test"):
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
    fn preserves_annotations_with_defaults_generics_and_unknown_types() -> anyhow::Result<()> {
        let source = textwrap::dedent(
            r#"
            def process(
                cert: FilePath = "/etc/cert.pem",
                output: pathlib.Path = Path("out.txt"),
                ids: list[int] = [1, 2],
                limit: int | None = None,
                timeout: Optional[float] = 5,
                cfg: CustomConfig = None,
            ):
                pass
        "#,
        );
        let functions = process_python_code(&source, None)?;
        let func = functions.first().context("Function should not be dropped")?;

        let by_name = |name: &str| {
            func.arguments
                .iter()
                .find(|a| a.name == name)
                .map(|a| a.spec.clone())
                .unwrap()
        };

        assert_eq!(
            by_name("cert"),
            PyArgumentSpec::FilePath(Some(PathBuf::from("/etc/cert.pem")))
        );
        assert_eq!(
            by_name("output"),
            PyArgumentSpec::PathlibPath(Some(PathBuf::from("out.txt")))
        );
        assert_eq!(
            by_name("ids"),
            PyArgumentSpec::list_of(
                PyArgumentSpec::Int(None),
                Some(vec![
                    PyArgumentSpec::Int(Some(1.into())),
                    PyArgumentSpec::Int(Some(2.into())),
                ]),
            )
        );
        assert_eq!(
            by_name("limit"),
            PyArgumentSpec::optional(PyArgumentSpec::Int(None), true)
        );
        assert_eq!(
            by_name("timeout"),
            PyArgumentSpec::optional(PyArgumentSpec::Float(Some(5.0)), false)
        );
        assert_eq!(
            by_name("cfg"),
            PyArgumentSpec::optional(
                PyArgumentSpec::UserDefinedType {
                    type_name: "CustomConfig".to_owned(),
                    default: None,
                },
                true,
            )
        );

        Ok(())
    }

    #[rstest]
    fn multiple_functions_in_module() -> anyhow::Result<()> {
        let source = textwrap::dedent(
            r#"
            def first_function():
                pass

            async def second_function(arg1: str):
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

    #[test]
    fn reports_one_based_line_and_char_column_on_syntax_error() {
        let source = "x = '🦀'\ndef broken(:\n    pass\n";
        let err = process_python_code(source, None).unwrap_err();
        assert_eq!(err.line, 2);
        assert_eq!(err.column, 12);
        assert!(err.to_string().starts_with("line 2:12:"));
    }
}
