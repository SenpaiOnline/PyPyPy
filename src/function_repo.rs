use crate::py;
use crate::py::filter::PyFuncFilter;
use crate::py::types::PyFuncRepr;
use slotmap::{SlotMap, new_key_type};
use std::path::{Path, PathBuf};

new_key_type! { pub(crate) struct FunctionKey; }

#[derive(Default)]
pub(crate) struct FunctionRepository {
    functions: SlotMap<FunctionKey, (PathBuf, PyFuncRepr)>,
    ordered_keys: Vec<FunctionKey>,
    module_path: PathBuf,
    only_decorated: bool,
}

impl FunctionRepository {
    pub(crate) fn new(module_path: impl AsRef<Path>) -> Self {
        let mut repo = Self {
            only_decorated: true,
            ..Default::default()
        };
        repo.set_module_path(module_path.as_ref().to_path_buf());
        repo
    }

    pub(crate) fn set_module_path(&mut self, module_path: PathBuf) {
        self.module_path = module_path;
        self.only_decorated = true;
        self.reload();
        if self.functions.is_empty() {
            let unfiltered = load_functions(&self.module_path, &filter_for_mode(false));
            if !unfiltered.0.is_empty() {
                self.only_decorated = false;
                self.functions = unfiltered.0;
                self.ordered_keys = unfiltered.1;
            }
        }
    }

    pub(crate) fn module_path(&self) -> &Path {
        &self.module_path
    }

    pub(crate) fn only_decorated(&self) -> bool {
        self.only_decorated
    }

    pub(crate) fn set_only_decorated(&mut self, only_decorated: bool) {
        if self.only_decorated != only_decorated {
            self.only_decorated = only_decorated;
            self.reload();
        }
    }

    pub(crate) fn reload(&mut self) {
        let (functions, ordered_keys) =
            load_functions(&self.module_path, &filter_for_mode(self.only_decorated));
        self.functions = functions;
        self.ordered_keys = ordered_keys;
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

fn load_functions(
    module_path: &Path,
    filter: &PyFuncFilter,
) -> (SlotMap<FunctionKey, (PathBuf, PyFuncRepr)>, Vec<FunctionKey>) {
    let mut function_map = SlotMap::with_key();
    let mut ordered_keys = Vec::new();

    py::process_py_module(module_path, Some(filter))
        .flat_map(|(path, funcs)| funcs.into_iter().map(move |func| (path.clone(), func)))
        .for_each(|value| {
            ordered_keys.push(function_map.insert(value));
        });

    (function_map, ordered_keys)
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
}
