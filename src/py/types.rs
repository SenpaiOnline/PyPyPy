use crate::py::parser::PyParserError;
use num_bigint::BigInt;
use pyo3::types::{PyComplex, PyList};
use pyo3::{Bound, IntoPyObject, IntoPyObjectExt, PyAny, PyErr, Python};
use rustpython_parser::ast::Constant;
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
    List(Option<Vec<PyArgumentSpec>>),
    FilePath(Option<PathBuf>),
    DirPath(Option<PathBuf>),
    UserDefinedType(String),
}

impl PyArgumentSpec {
    pub(crate) fn parse(&self, input: &str) -> anyhow::Result<PyArg> {
        use PyArgumentSpec::*;
        match self {
            Int(_) => Ok(PyArg::Int(input.parse()?)),
            Str(_) | Dynamic => Ok(PyArg::Str(input.to_string())),
            Bool(_) => Ok(PyArg::Bool(input.parse()?)),
            Float(_) => Ok(PyArg::Float(input.parse()?)),
            Complex(_) => {
                let parts: Vec<&str> = input.split(',').collect();
                if parts.len() != 2 {
                    anyhow::bail!("Complex numbers must be in 'real,imag' format");
                }
                Ok(PyArg::Complex(
                    parts[0].trim().parse()?,
                    parts[1].trim().parse()?,
                ))
            }
            Bytes(_) => Ok(PyArg::Bytes(hex::decode(input)?)),
            FilePath(_) => Ok(PyArg::FilePath(input.into())),
            DirPath(_) => Ok(PyArg::DirPath(input.into())),
            List(_) => {
                let args = input
                    .split(',')
                    .map(|s| PyArg::Str(s.trim().to_string()))
                    .collect();
                Ok(PyArg::List(args))
            }
            UserDefinedType(_) => Ok(PyArg::Str(input.to_string())),
        }
    }

    pub(crate) fn default_to_string(&self) -> String {
        use PyArgumentSpec::*;
        match self {
            Int(Some(v)) => v.to_string(),
            Str(Some(v)) => v.clone(),
            Bool(Some(v)) => v.to_string(),
            Bool(None) => "false".to_string(),
            Float(Some(v)) => v.to_string(),
            Complex(Some((r, i))) => format!("{r},{i}"),
            Bytes(Some(v)) => hex::encode(v),
            FilePath(Some(v)) => v.to_string_lossy().into_owned(),
            DirPath(Some(v)) => v.to_string_lossy().into_owned(),
            List(Some(v)) => v
                .iter()
                .map(|t| t.default_to_string())
                .collect::<Vec<_>>()
                .join(","),
            _ => String::new(),
        }
    }
}

impl Display for PyArgumentSpec {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        use PyArgumentSpec::*;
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
            UserDefinedType(type_name) => write!(f, "[{type_name}]"),
        }
    }
}

impl FromStr for PyArgumentSpec {
    type Err = PyParserError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "int" => Ok(Self::Int(None)),
            "str" => Ok(Self::Str(None)),
            "bool" => Ok(Self::Bool(None)),
            "float" => Ok(Self::Float(None)),
            "complex" => Ok(Self::Complex(None)),
            "filepath" => Ok(Self::FilePath(None)),
            "dirpath" => Ok(Self::DirPath(None)),
            _ => Err(Self::Err::UnexpectedSpec(format!("unknown type: {s}"))),
        }
    }
}

impl From<Constant> for PyArgumentSpec {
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
            Tuple(t) => Self::List(Some(t.into_iter().map(PyArgumentSpec::from).collect())),
        }
    }
}

#[derive(Debug)]
pub(crate) enum PyArg {
    Int(BigInt),
    Str(String),
    Bool(bool),
    Float(f64),
    Complex(f64, f64),
    Bytes(Vec<u8>),
    List(Vec<PyArg>),
    FilePath(PathBuf),
    DirPath(PathBuf),
}

impl<'py> IntoPyObject<'py> for PyArg {
    type Target = PyAny;

    type Output = Bound<'py, Self::Target>;

    type Error = PyErr;

    fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        match self {
            PyArg::Int(val) => val.into_bound_py_any(py),
            PyArg::Str(val) => val.into_bound_py_any(py),
            PyArg::Bool(val) => val.into_bound_py_any(py),
            PyArg::Float(val) => val.into_bound_py_any(py),
            PyArg::Bytes(val) => val.into_bound_py_any(py),
            PyArg::FilePath(val) => val.to_string_lossy().into_bound_py_any(py),
            PyArg::DirPath(val) => val.to_string_lossy().into_bound_py_any(py),
            PyArg::Complex(real, imag) => {
                PyComplex::from_doubles(py, real, imag).into_bound_py_any(py)
            }
            PyArg::List(vals) => {
                let elements = vals
                    .into_iter()
                    .map(|v| v.into_bound_py_any(py))
                    .collect::<Result<Vec<_>, _>>();
                PyList::new(py, elements)?.into_bound_py_any(py)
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
    pub(crate) name: String, // let's assume for now that we won't be parsing lambda functions...
    pub(crate) arguments: Vec<Argument>,
    pub(crate) decorators: Vec<Decorator>,
}
