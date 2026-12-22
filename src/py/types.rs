use num_bigint::BigInt;
use rustpython_parser::ast::Constant;
use serde_json::{Value, json};
use std::fmt::{Display, Formatter};
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) enum PyArgumentSpec {
    #[default]
    Dynamic,
    Int(Option<BigInt>),
    Str(Option<String>),
    Bool(Option<bool>),
    Float(Option<f64>),
    Complex(Option<(f64, f64)>),
    Bytes(Option<Vec<u8>>),
    List {
        element: Box<PyArgumentSpec>,
        default: Option<Vec<PyArgumentSpec>>,
    },
    FilePath(Option<PathBuf>),
    DirPath(Option<PathBuf>),
    PathlibPath(Option<PathBuf>),
    Optional {
        inner: Box<PyArgumentSpec>,
        default_is_none: bool,
    },
    UserDefinedType {
        type_name: String,
        default: Option<String>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ArgInput {
    pub(crate) text: String,
    pub(crate) is_none: bool,
}

impl ArgInput {
    pub(crate) fn from_spec(spec: &PyArgumentSpec) -> Self {
        Self {
            text: spec.default_to_string(),
            is_none: matches!(
                spec,
                PyArgumentSpec::Optional {
                    default_is_none: true,
                    ..
                }
            ),
        }
    }
}

impl PyArgumentSpec {
    pub(crate) fn list_of(element: PyArgumentSpec, default: Option<Vec<PyArgumentSpec>>) -> Self {
        Self::List {
            element: Box::new(element),
            default,
        }
    }

    pub(crate) fn optional(inner: PyArgumentSpec, default_is_none: bool) -> Self {
        match inner {
            Self::Optional { inner, .. } => Self::Optional {
                inner,
                default_is_none,
            },
            other => Self::Optional {
                inner: Box::new(other),
                default_is_none,
            },
        }
    }

    pub(crate) fn with_default(self, default_spec: PyArgumentSpec) -> Self {
        use PyArgumentSpec::*;
        match (self, default_spec) {
            (Optional { inner, .. }, def) => Self::optional(inner.with_default(def), false),
            (Dynamic, def) => def,
            (Int(_), Int(Some(v))) => Int(Some(v)),
            (Str(_), Str(Some(v))) => Str(Some(v)),
            (Bool(_), Bool(Some(v))) => Bool(Some(v)),
            (Float(_), Float(Some(v))) => Float(Some(v)),
            (Float(_), Int(Some(v))) => Float(v.to_string().parse().ok()),
            (Complex(_), Complex(Some(v))) => Complex(Some(v)),
            (Complex(_), Float(Some(r))) => Complex(Some((r, 0.0))),
            (Complex(_), Int(Some(r))) => Complex(r.to_string().parse().ok().map(|v| (v, 0.0))),
            (Bytes(_), Bytes(Some(v))) => Bytes(Some(v)),
            (List { element, .. }, List { default: Some(items), .. }) => List {
                element,
                default: Some(items),
            },
            (FilePath(_), def) => {
                let s = def.default_to_string();
                FilePath((!s.is_empty()).then(|| PathBuf::from(s)))
            }
            (DirPath(_), def) => {
                let s = def.default_to_string();
                DirPath((!s.is_empty()).then(|| PathBuf::from(s)))
            }
            (PathlibPath(_), def) => {
                let s = def.default_to_string();
                PathlibPath((!s.is_empty()).then(|| PathBuf::from(s)))
            }
            (UserDefinedType { type_name, .. }, def) => {
                let s = def.default_to_string();
                UserDefinedType {
                    type_name,
                    default: (!s.is_empty()).then_some(s),
                }
            }
            (ann, _) => ann,
        }
    }

    pub(crate) fn parse_input(&self, input: &ArgInput) -> Result<PyArg, String> {
        if let Self::Optional { inner, .. } = self {
            if input.is_none {
                return Ok(PyArg::None);
            }
            return inner.parse(&input.text);
        }
        self.parse(&input.text)
    }

    pub(crate) fn parse(&self, input: &str) -> Result<PyArg, String> {
        use PyArgumentSpec::*;
        match self {
            Int(_) => input
                .trim()
                .parse()
                .map(PyArg::Int)
                .map_err(|e: num_bigint::ParseBigIntError| e.to_string()),
            Str(_) | Dynamic | UserDefinedType { .. } => Ok(PyArg::Str(input.to_owned())),
            Bool(_) => input
                .trim()
                .parse()
                .map(PyArg::Bool)
                .map_err(|e: std::str::ParseBoolError| e.to_string()),
            Float(_) => input
                .trim()
                .parse()
                .map(PyArg::Float)
                .map_err(|e: std::num::ParseFloatError| e.to_string()),
            Complex(_) => {
                let Some((re, im)) = input.split_once(',') else {
                    return Err("Complex numbers must be in 'real,imag' format".to_owned());
                };
                if im.contains(',') {
                    return Err("Complex numbers must be in 'real,imag' format".to_owned());
                }
                let real = re
                    .trim()
                    .parse()
                    .map_err(|e: std::num::ParseFloatError| e.to_string())?;
                let imag = im
                    .trim()
                    .parse()
                    .map_err(|e: std::num::ParseFloatError| e.to_string())?;
                Ok(PyArg::Complex(real, imag))
            }
            Bytes(_) => hex::decode(input.trim())
                .map(PyArg::Bytes)
                .map_err(|e| e.to_string()),
            FilePath(_) => Ok(PyArg::FilePath(PathBuf::from(input))),
            DirPath(_) => Ok(PyArg::DirPath(PathBuf::from(input))),
            PathlibPath(_) => Ok(PyArg::PathlibPath(PathBuf::from(input))),
            List { element, .. } => {
                if input.trim().is_empty() {
                    return Ok(PyArg::List(Vec::new()));
                }
                let items = input
                    .split(',')
                    .map(|part| element.parse(part.trim()))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(PyArg::List(items))
            }
            Optional { inner, .. } => {
                if input.trim().is_empty() {
                    Ok(PyArg::None)
                } else {
                    inner.parse(input)
                }
            }
        }
    }

    pub(crate) fn default_to_string(&self) -> String {
        use PyArgumentSpec::*;
        match self {
            Int(Some(v)) => v.to_string(),
            Str(Some(v)) => v.clone(),
            Bool(Some(v)) => v.to_string(),
            Bool(None) => "false".to_owned(),
            Float(Some(v)) => v.to_string(),
            Complex(Some((r, i))) => format!("{r},{i}"),
            Bytes(Some(v)) => hex::encode(v),
            FilePath(Some(v)) | DirPath(Some(v)) | PathlibPath(Some(v)) => {
                v.to_string_lossy().into_owned()
            }
            List {
                default: Some(items),
                ..
            } => items
                .iter()
                .map(Self::default_to_string)
                .collect::<Vec<_>>()
                .join(", "),
            Optional {
                inner,
                default_is_none: false,
            } => inner.default_to_string(),
            UserDefinedType {
                default: Some(v), ..
            } => v.clone(),
            _ => String::new(),
        }
    }

    pub(crate) fn kind_without_default(&self) -> Self {
        use PyArgumentSpec::*;
        match self {
            Dynamic => Dynamic,
            Int(_) => Int(None),
            Str(_) => Str(None),
            Bool(_) => Bool(None),
            Float(_) => Float(None),
            Complex(_) => Complex(None),
            Bytes(_) => Bytes(None),
            List { element, .. } => Self::list_of((**element).clone(), None),
            FilePath(_) => FilePath(None),
            DirPath(_) => DirPath(None),
            PathlibPath(_) => PathlibPath(None),
            Optional { inner, .. } => Self::optional(inner.kind_without_default(), false),
            UserDefinedType { type_name, .. } => UserDefinedType {
                type_name: type_name.clone(),
                default: None,
            },
        }
    }

    pub(crate) fn type_label(&self) -> String {
        use PyArgumentSpec::*;
        match self {
            Int(_) => "int".to_owned(),
            Str(_) | Dynamic => "str".to_owned(),
            Bool(_) => "bool".to_owned(),
            Float(_) => "float".to_owned(),
            Complex(_) => "complex".to_owned(),
            Bytes(_) => "bytes".to_owned(),
            List { element, .. } => {
                if matches!(**element, Dynamic) {
                    "list".to_owned()
                } else {
                    format!("list[{}]", element.type_label())
                }
            }
            FilePath(_) => "filepath".to_owned(),
            DirPath(_) => "dirpath".to_owned(),
            PathlibPath(_) => "path".to_owned(),
            Optional { inner, .. } => format!("{}?", inner.type_label()),
            UserDefinedType { type_name, .. } => type_name.clone(),
        }
    }
}

impl Display for PyArgumentSpec {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}]", self.type_label())
    }
}

impl FromStr for PyArgumentSpec {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let spec = match s.to_lowercase().as_str() {
            "int" => Self::Int(None),
            "str" => Self::Str(None),
            "bool" => Self::Bool(None),
            "float" => Self::Float(None),
            "complex" => Self::Complex(None),
            "bytes" | "bytearray" => Self::Bytes(None),
            "list" | "sequence" | "iterable" | "tuple" | "set" => {
                Self::list_of(Self::Dynamic, None)
            }
            "filepath" => Self::FilePath(None),
            "dirpath" => Self::DirPath(None),
            "path" | "pathlib.path" => Self::PathlibPath(None),
            "any" | "object" => Self::Dynamic,
            _ => Self::UserDefinedType {
                type_name: s.to_owned(),
                default: None,
            },
        };
        Ok(spec)
    }
}

impl From<Constant> for PyArgumentSpec {
    fn from(constant: Constant) -> Self {
        use Constant::*;
        match constant {
            None => Self::optional(Self::Dynamic, true),
            Ellipsis => Self::Dynamic,
            Bool(b) => Self::Bool(Some(b)),
            Str(s) => Self::Str(Some(s)),
            Bytes(b) => Self::Bytes(Some(b)),
            Int(i) => Self::Int(Some(i)),
            Float(f) => Self::Float(Some(f)),
            Complex { real, imag } => Self::Complex(Some((real, imag))),
            Tuple(t) => {
                let items: Vec<_> = t.into_iter().map(PyArgumentSpec::from).collect();
                let elem = infer_list_element_spec(&items);
                Self::list_of(elem, Some(items))
            }
        }
    }
}

pub(crate) fn infer_list_element_spec(items: &[PyArgumentSpec]) -> PyArgumentSpec {
    let Some(first) = items.first() else {
        return PyArgumentSpec::Dynamic;
    };
    let candidate = first.kind_without_default();
    if items
        .iter()
        .skip(1)
        .all(|item| item.kind_without_default() == candidate)
    {
        candidate
    } else {
        PyArgumentSpec::Dynamic
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PyArg {
    None,
    Int(BigInt),
    Str(String),
    Bool(bool),
    Float(f64),
    Complex(f64, f64),
    Bytes(Vec<u8>),
    List(Vec<PyArg>),
    FilePath(PathBuf),
    DirPath(PathBuf),
    PathlibPath(PathBuf),
}

impl PyArg {
    pub(crate) fn to_json(&self) -> Value {
        match self {
            PyArg::None => json!({ "type": "none", "value": Value::Null }),
            PyArg::Int(v) => json!({ "type": "int", "value": v.to_string() }),
            PyArg::Str(v) => json!({ "type": "str", "value": v }),
            PyArg::Bool(v) => json!({ "type": "bool", "value": v }),
            PyArg::Float(v) => json!({ "type": "float", "value": v.to_string() }),
            PyArg::Complex(r, i) => {
                json!({ "type": "complex", "value": [r.to_string(), i.to_string()] })
            }
            PyArg::Bytes(v) => json!({ "type": "bytes", "value": hex::encode(v) }),
            PyArg::List(items) => {
                let encoded: Vec<_> = items.iter().map(Self::to_json).collect();
                json!({ "type": "list", "value": encoded })
            }
            PyArg::FilePath(p) | PyArg::DirPath(p) => {
                json!({ "type": "str", "value": p.to_string_lossy() })
            }
            PyArg::PathlibPath(p) => {
                json!({ "type": "path", "value": p.to_string_lossy() })
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Argument {
    pub(crate) name: String,
    pub(crate) spec: PyArgumentSpec,
}

#[derive(Debug, Clone)]
pub(crate) struct DecoratorArgument {
    pub(crate) key: Option<String>,
    pub(crate) value: Constant,
}

#[derive(Debug, Clone)]
pub(crate) struct Decorator {
    pub(crate) name: String,
    pub(crate) args: Vec<DecoratorArgument>,
}

#[derive(Debug, Clone)]
pub(crate) struct PyFuncRepr {
    pub(crate) name: String,
    pub(crate) arguments: Vec<Argument>,
    pub(crate) decorators: Vec<Decorator>,
}

impl PyFuncRepr {
    pub(crate) fn display_name(&self) -> &str {
        for dec in &self.decorators {
            if dec.name == "exec_task" {
                for arg in &dec.args {
                    if arg.key.as_deref() == Some("display_name")
                        && let Constant::Str(label) = &arg.value
                        && !label.is_empty()
                    {
                        return label.as_str();
                    }
                }
            }
        }
        &self.name
    }

    pub(crate) fn is_immediate_run(&self) -> bool {
        self.decorators.iter().any(|dec| {
            dec.name == "exec_task"
                && dec.args.iter().any(|arg| {
                    arg.key.as_deref() == Some("immediate_run")
                        && arg.value == Constant::Bool(true)
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_arbitrary_precision_and_special_types_to_tagged_json() {
        let huge: BigInt = "9999999999999999999999999999999999999999".parse().unwrap();
        assert_eq!(
            PyArg::Int(huge).to_json(),
            json!({ "type": "int", "value": "9999999999999999999999999999999999999999" })
        );
        assert_eq!(
            PyArg::None.to_json(),
            json!({ "type": "none", "value": null })
        );
        assert_eq!(
            PyArg::PathlibPath(PathBuf::from("/tmp/data.csv")).to_json(),
            json!({ "type": "path", "value": "/tmp/data.csv" })
        );
        assert_eq!(
            PyArg::Complex(1.5, -2.25).to_json(),
            json!({ "type": "complex", "value": ["1.5", "-2.25"] })
        );
        assert_eq!(
            PyArg::Bytes(vec![0xde, 0xad, 0xbe, 0xef]).to_json(),
            json!({ "type": "bytes", "value": "deadbeef" })
        );
        assert_eq!(
            PyArg::List(vec![PyArg::Bool(true), PyArg::Str("hi".to_owned())]).to_json(),
            json!({
                "type": "list",
                "value": [
                    { "type": "bool", "value": true },
                    { "type": "str", "value": "hi" }
                ]
            })
        );
    }

    #[test]
    fn parses_typed_lists_and_empty_lists() {
        let spec = PyArgumentSpec::list_of(PyArgumentSpec::Int(None), None);
        assert_eq!(spec.parse("").unwrap(), PyArg::List(vec![]));
        assert_eq!(
            spec.parse("1, -2, 42").unwrap(),
            PyArg::List(vec![
                PyArg::Int(1.into()),
                PyArg::Int((-2).into()),
                PyArg::Int(42.into()),
            ])
        );
    }

    #[test]
    fn parses_optional_inputs_distinguishing_none_from_empty_string() {
        let opt_str = PyArgumentSpec::optional(PyArgumentSpec::Str(None), true);
        let default_input = ArgInput::from_spec(&opt_str);
        assert!(default_input.is_none);
        assert_eq!(opt_str.parse_input(&default_input).unwrap(), PyArg::None);

        let empty_str_input = ArgInput {
            text: String::new(),
            is_none: false,
        };
        assert_eq!(
            opt_str.parse_input(&empty_str_input).unwrap(),
            PyArg::Str(String::new())
        );
    }
}
