use crate::py::{self, ModuleError};
use crate::py::filter::PyFuncFilter;
use crate::py::types::PyFuncRepr;
use slotmap::{SlotMap, new_key_type};
use std::path::{Path, PathBuf};

new_key_type! { pub(crate) struct FunctionKey; }

#[derive(Debug, Clone)]
pub(crate) struct RepoSnapshot {
    module_path: PathBuf,
    only_decorated: bool,
    entries: Vec<(PathBuf, PyFuncRepr)>,
    errors: Vec<ModuleError>,
}

pub(crate) fn scan_target(module_path: PathBuf) -> RepoSnapshot {
    let report = py::discover_py_modules(&module_path, None);
    let decorated_filter = filter_for_mode(true);
    let decorated = filter_modules(&report.modules, &decorated_filter);

    let (only_decorated, entries) = if !decorated.is_empty() {
        (true, decorated)
    } else {
        let public_filter = filter_for_mode(false);
        (false, filter_modules(&report.modules, &public_filter))
    };

    RepoSnapshot {
        module_path,
        only_decorated,
        entries,
        errors: report.errors,
    }
}

pub(crate) fn scan_with_mode(module_path: PathBuf, only_decorated: bool) -> RepoSnapshot {
    let filter = filter_for_mode(only_decorated);
    let report = py::discover_py_modules(&module_path, Some(&filter));
    let entries = report
        .modules
        .into_iter()
        .flat_map(|(path, funcs)| funcs.into_iter().map(move |func| (path.clone(), func)))
        .collect();

    RepoSnapshot {
        module_path,
        only_decorated,
        entries,
        errors: report.errors,
    }
}

#[derive(Default)]
pub(crate) struct FunctionRepository {
    functions: SlotMap<FunctionKey, (PathBuf, PyFuncRepr)>,
    ordered_keys: Vec<FunctionKey>,
    errors: Vec<ModuleError>,
    module_path: PathBuf,
    only_decorated: bool,
}

impl FunctionRepository {
    #[cfg(test)]
    pub(crate) fn new(module_path: impl AsRef<Path>) -> Self {
        let mut repo = Self::default();
        repo.apply_snapshot(scan_target(module_path.as_ref().to_path_buf()));
        repo
    }

    pub(crate) fn begin_target_scan(&mut self, module_path: PathBuf) {
        self.module_path = module_path;
        self.functions.clear();
        self.ordered_keys.clear();
        self.errors.clear();
    }

    pub(crate) fn apply_snapshot(&mut self, snapshot: RepoSnapshot) {
        self.module_path = snapshot.module_path;
        self.only_decorated = snapshot.only_decorated;
        self.errors = snapshot.errors;

        let mut functions = SlotMap::with_capacity_and_key(snapshot.entries.len());
        let mut ordered_keys = Vec::with_capacity(snapshot.entries.len());
        for entry in snapshot.entries {
            ordered_keys.push(functions.insert(entry));
        }
        self.functions = functions;
        self.ordered_keys = ordered_keys;
    }

    pub(crate) fn module_path(&self) -> &Path {
        &self.module_path
    }

    pub(crate) fn has_target(&self) -> bool {
        !self.module_path.as_os_str().is_empty()
    }

    pub(crate) fn only_decorated(&self) -> bool {
        self.only_decorated
    }

    #[cfg(test)]
    pub(crate) fn set_only_decorated(&mut self, only_decorated: bool) {
        if self.only_decorated != only_decorated {
            let snapshot = scan_with_mode(self.module_path.clone(), only_decorated);
            self.apply_snapshot(snapshot);
        }
    }

    pub(crate) fn parse_errors(&self) -> &[ModuleError] {
        &self.errors
    }

    pub(crate) fn get_function(&self, key: FunctionKey) -> Option<&(PathBuf, PyFuncRepr)> {
        self.functions.get(key)
    }

    pub(crate) fn get_all_functions(
        &self,
    ) -> impl Iterator<Item = (FunctionKey, &(PathBuf, PyFuncRepr))> {
        self.ordered_keys
            .iter()
            .filter_map(|&key| self.functions.get(key).map(|val| (key, val)))
    }

    pub(crate) fn find_by_identity(&self, path: &Path, func_name: &str) -> Option<FunctionKey> {
        self.ordered_keys.iter().copied().find(|&key| {
            self.functions
                .get(key)
                .is_some_and(|(p, f)| p == path && f.name == func_name)
        })
    }

    pub(crate) fn format_relative_path(&self, file_path: &Path) -> String {
        if self.module_path.is_dir()
            && let Ok(rel) = file_path.strip_prefix(&self.module_path)
        {
            return rel.display().to_string();
        }
        file_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| file_path.display().to_string())
    }

    pub(crate) fn total_count(&self) -> usize {
        self.functions.len()
    }
}

fn filter_for_mode(only_decorated: bool) -> PyFuncFilter {
    if only_decorated {
        PyFuncFilter::new().with_decorator("exec_task")
    } else {
        PyFuncFilter::new().exclude_private(true)
    }
}

fn filter_modules(
    modules: &[(PathBuf, Vec<PyFuncRepr>)],
    filter: &PyFuncFilter,
) -> Vec<(PathBuf, PyFuncRepr)> {
    modules
        .iter()
        .flat_map(|(path, funcs)| {
            funcs
                .iter()
                .filter(|func| filter.matches_repr(func))
                .map(move |func| (path.clone(), func.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn falls_back_to_public_functions_when_no_exec_task_decorator_is_present() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("plain.py"),
            "def _helper(): pass\ndef run_report(): pass\n",
        )
        .unwrap();

        let repo = FunctionRepository::new(dir.path());
        assert!(!repo.only_decorated());
        assert_eq!(repo.total_count(), 1);
        let (_, (_, func)) = repo.get_all_functions().next().unwrap();
        assert_eq!(func.name, "run_report");
    }

    #[test]
    fn defaults_to_decorated_only_when_exec_task_is_used() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("tasks.py"),
            "@exec_task\ndef task_one(): pass\ndef helper_two(): pass\n",
        )
        .unwrap();

        let mut repo = FunctionRepository::new(dir.path());
        assert!(repo.only_decorated());
        assert_eq!(repo.total_count(), 1);

        repo.set_only_decorated(false);
        assert_eq!(repo.total_count(), 2);
    }

    #[test]
    fn retains_parse_errors_and_unfiltered_mode_when_broken_file_has_no_functions() {
        let dir = tempdir().unwrap();
        let broken = dir.path().join("broken.py");
        fs::write(&broken, "def incomplete(\n").unwrap();

        let repo = FunctionRepository::new(dir.path());
        assert!(!repo.only_decorated());
        assert_eq!(repo.total_count(), 0);
        assert_eq!(repo.parse_errors().len(), 1);
        assert_eq!(repo.parse_errors()[0].path, broken);
    }
}
