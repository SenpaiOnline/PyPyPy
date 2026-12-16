pub(crate) mod builder;
pub(crate) mod filter;
mod parser;
pub(crate) mod types;

use crate::py::filter::PyFuncFilter;
use crate::py::types::PyFuncRepr;
use parser::process_python_code;
use std::fs;
use std::path::{Path, PathBuf};
use tracing::warn;
use walkdir::{DirEntry, WalkDir};

const IGNORED_DIRS: &[&str] = &[
    "__pycache__",
    "venv",
    "site-packages",
    "node_modules",
    "target",
    "dist",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModuleError {
    pub(crate) path: PathBuf,
    pub(crate) message: String,
}

#[derive(Debug, Default)]
pub(crate) struct DiscoveryReport {
    pub(crate) modules: Vec<(PathBuf, Vec<PyFuncRepr>)>,
    pub(crate) errors: Vec<ModuleError>,
}

pub(crate) fn discover_py_modules(
    module_path: impl AsRef<Path>,
    filter: Option<&PyFuncFilter>,
) -> DiscoveryReport {
    let mut report = DiscoveryReport::default();

    let entries = WalkDir::new(module_path)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !is_ignored_dir(e));

    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                if let Some(path) = err.path().map(Path::to_path_buf) {
                    warn!("Failed to traverse {path:?}: {err}");
                    report.errors.push(ModuleError {
                        path,
                        message: err.to_string(),
                    });
                }
                continue;
            }
        };

        if !entry.file_type().is_file() || entry.path().extension() != Some("py".as_ref()) {
            continue;
        }

        let path = entry.into_path();
        let content = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(err) => {
                warn!("Failed to read python module at {path:?}: {err}");
                report.errors.push(ModuleError {
                    path,
                    message: err.to_string(),
                });
                continue;
            }
        };

        match process_python_code(&content, filter) {
            Ok(funcs) => report.modules.push((path, funcs)),
            Err(err) => {
                warn!("Failed to parse python module at {path:?}: {err}");
                report.errors.push(ModuleError {
                    path,
                    message: err.to_string(),
                });
            }
        }
    }

    report
}

fn is_ignored_dir(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    let Some(name) = entry.file_name().to_str() else {
        return false;
    };
    name.starts_with('.')
        || IGNORED_DIRS.contains(&name)
        || entry.path().join("pyvenv.cfg").is_file()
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

        let venv_file = root.path().join(".venv").join("lib").join("site.py");
        fs::create_dir_all(venv_file.parent().unwrap()).unwrap();
        fs::write(&venv_file, "def ignored():\n    pass\n").unwrap();

        let named_venv_file = root.path().join("venv").join("pkg.py");
        fs::create_dir_all(named_venv_file.parent().unwrap()).unwrap();
        fs::write(&named_venv_file, "def also_ignored():\n    pass\n").unwrap();

        let custom_venv = root.path().join("custom_env");
        fs::create_dir_all(&custom_venv).unwrap();
        fs::write(custom_venv.join("pyvenv.cfg"), "home = /usr/bin\n").unwrap();
        fs::write(custom_venv.join("dep.py"), "def venv_dep():\n    pass\n").unwrap();

        let real_env_pkg = root.path().join("env");
        fs::create_dir_all(&real_env_pkg).unwrap();
        fs::write(
            real_env_pkg.join("config.py"),
            "def load_env():\n    return {}\n",
        )
        .unwrap();

        let report = discover_py_modules(root.path(), None);
        assert!(report.errors.is_empty());
        assert_eq!(report.modules.len(), 2);
        assert_eq!(report.modules[0].0, standalone);
        assert_eq!(report.modules[0].1[0].name, "run_job");
        assert_eq!(report.modules[1].1[0].name, "load_env");
    }

    #[test]
    fn supports_single_python_file_target() {
        let root = tempdir().unwrap();
        let script = root.path().join("single.py");
        fs::write(&script, "def entry():\n    pass\n").unwrap();

        let report = discover_py_modules(&script, None);
        assert!(report.errors.is_empty());
        assert_eq!(report.modules.len(), 1);
        assert_eq!(report.modules[0].1[0].name, "entry");
    }

    #[test]
    fn captures_syntax_errors_without_dropping_valid_siblings() {
        let root = tempdir().unwrap();
        let valid = root.path().join("alpha.py");
        let broken = root.path().join("broken.py");

        fs::write(&valid, "def healthy():\n    return 1\n").unwrap();
        fs::write(&broken, "def broken_syntax(:\n    pass\n").unwrap();

        let report = discover_py_modules(root.path(), None);
        assert_eq!(report.modules.len(), 1);
        assert_eq!(report.modules[0].0, valid);
        assert_eq!(report.errors.len(), 1);
        assert_eq!(report.errors[0].path, broken);
        assert!(report.errors[0].message.contains("line 1:"));
    }
}
