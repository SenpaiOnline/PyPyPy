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
use walkdir::{DirEntry, WalkDir};

const IGNORED_DIRS: &[&str] = &[
    "__pycache__",
    "venv",
    "env",
    "site-packages",
    "node_modules",
    "target",
    "build",
    "dist",
];

pub(crate) fn process_py_module(
    module_path: impl AsRef<Path>,
    filter: Option<&PyFuncFilter>,
) -> impl Iterator<Item = (PathBuf, Vec<PyFuncRepr>)> {
    WalkDir::new(module_path)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !is_ignored_dir(e))
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && e.path().extension() == Some("py".as_ref()))
        .filter_map(|e| {
            let path = e.path().to_path_buf();
            fs::read_to_string(&path)
                .ok()
                .map(|content| (path, content))
        })
        .filter_map(
            move |(path, content)| match process_python_code(&content, filter) {
                Ok(vec) => Some((path, vec)),
                Err(err) => {
                    error!("Failed to process python module at {path:?}, due to {err}");
                    None
                }
            },
        )
}

fn is_ignored_dir(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    let Some(name) = entry.file_name().to_str() else {
        return false;
    };
    name.starts_with('.') || IGNORED_DIRS.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn discovers_standalone_scripts_and_skips_virtualenvs() {
        let root = tempdir().unwrap();
        let standalone = root.path().join("clean_data.py");
        fs::write(&standalone, "def run_job():\n    return 1\n").unwrap();

        let venv_file = root
            .path()
            .join(".venv")
            .join("lib")
            .join("site.py");
        fs::create_dir_all(venv_file.parent().unwrap()).unwrap();
        fs::write(&venv_file, "def ignored():\n    pass\n").unwrap();

        let named_venv_file = root.path().join("venv").join("pkg.py");
        fs::create_dir_all(named_venv_file.parent().unwrap()).unwrap();
        fs::write(&named_venv_file, "def also_ignored():\n    pass\n").unwrap();

        let discovered: Vec<_> = process_py_module(root.path(), None).collect();
        assert_eq!(discovered.len(), 1);
        assert_eq!(discovered[0].0, standalone);
        assert_eq!(discovered[0].1[0].name, "run_job");
    }

    #[test]
    fn supports_single_python_file_target() {
        let root = tempdir().unwrap();
        let script = root.path().join("single.py");
        fs::write(&script, "def entry():\n    pass\n").unwrap();

        let discovered: Vec<_> = process_py_module(&script, None).collect();
        assert_eq!(discovered.len(), 1);
        assert_eq!(discovered[0].1[0].name, "entry");
    }
}
