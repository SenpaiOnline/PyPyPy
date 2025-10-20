pub(crate) mod builder;
pub(crate) mod filter;
mod parser;
pub(crate) mod types;

use crate::py::filter::PyFuncFilter;
use crate::py::types::PyFuncRepr;
use parser::process_python_code;
use std::fs;
use std::path::{Path, PathBuf};
use tracing::error;
use walkdir::WalkDir;

pub(crate) fn process_py_module(
    module_path: impl AsRef<Path>,
    filter: Option<&PyFuncFilter>,
) -> impl Iterator<Item = (PathBuf, Vec<PyFuncRepr>)> {
    WalkDir::new(module_path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file() && e.path().extension() == Some("py".as_ref()))
        .filter(|e| {
            e.path()
                .parent()
                .map_or(false, |p| p.join("__init__.py").exists())
        })
        .filter_map(|e| {
            let path = e.path().to_path_buf();
            fs::read_to_string(&path)
                .ok()
                .map(|content| (path, content))
        })
        .filter_map(
            move |(path, content)| match process_python_code(&content, filter.as_ref()) {
                Ok(vec) => Some((path, vec)),
                Err(err) => {
                    error!("Failed to process python module at {path:?}, due to {err}");
                    None
                }
            },
        )
}
