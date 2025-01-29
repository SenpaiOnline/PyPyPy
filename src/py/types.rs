use num_bigint::BigInt;
use rustpython_parser::ast::Constant;
use std::fmt::{Display, Formatter};
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Debug, Clone, Default)]
pub(crate) enum PyType {
    #[default]
    Dynamic,
    Int(Option<BigInt>),
    Str(Option<String>),
    Bool(Option<bool>),
    Float(Option<f64>),
    Complex(Option<(f64, f64)>),
    Bytes(Option<Vec<u8>>),
    List(Option<Vec<PyType>>),
    FilePath(Option<PathBuf>),
    DirPath(Option<PathBuf>),
    UserDefinedClass(String),
}

impl Display for PyType {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        use PyType::*;
        match self { 
            Int(_) => write!(f, "[int]"),
            Str(_) | Dynamic => write!(f, "[str]"),
            Bool(_) => write!(f, "[bool]"),
            Float(_) => write!(f, "[float]"),
            Complex(_) => write!(f, "[complex]"),
            Bytes(_) => write!(f, "[bytes]"),
            List(_) => write!(f, "[list]"),
            FilePath(_) => write!(f, "[filepath]"),
            DirPath(_) => write!(f, "[dirpath]"),
            UserDefinedClass(class_name) => write!(f, "[{class_name}]"),
        }
    }
}

impl FromStr for PyType {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "int" => Ok(Self::Int(None)),
            "str" => Ok(Self::Str(None)),
            "bool" => Ok(Self::Bool(None)),
            "float" => Ok(Self::Float(None)),
            "complex" => Ok(Self::Complex(None)),
            "filepath" => Ok(Self::FilePath(None)),
            "dirpath" => Ok(Self::DirPath(None)),
            _ => anyhow::bail!("unknown type: {s}"),
        }
    }
}

impl From<Constant> for PyType {
    fn from(constant: Constant) -> Self {
        use Constant::*;
        match constant {
            None | Ellipsis => Self::Dynamic,
            Bool(b) => Self::Bool(Some(b)),
            Str(s) => Self::Str(Some(s)),
            Bytes(b) => Self::Bytes(Some(b)),
            Int(i) => Self::Int(Some(i)),
            Float(f) => Self::Float(Some(f)),
            Complex { real, imag } => Self::Complex(Some((real, imag))),
            Tuple(t) => Self::List(Some(
                t.into_iter().map(PyType::from).collect(),
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Argument {
    pub(crate) name: String,
    pub(crate) typed_value: PyType,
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
    pub(crate) name: String, // let's assume for now that we won't be parsing lambda functions...
    pub(crate) arguments: Vec<Argument>,
    pub(crate) decorators: Vec<Decorator>,
}