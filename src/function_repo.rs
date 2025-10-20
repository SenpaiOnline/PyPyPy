use crate::py;
use crate::py::filter::PyFuncFilter;
use crate::py::types::PyFuncRepr;
use slotmap::{SlotMap, new_key_type};
use std::path::{Path, PathBuf};

new_key_type! { pub(crate) struct FunctionKey; }

#[derive(Default)]
pub(crate) struct FunctionRepository {
    functions: SlotMap<FunctionKey, (PathBuf, PyFuncRepr)>,
    module_path: PathBuf,
    filter: PyFuncFilter,
}

impl FunctionRepository {
    pub(crate) fn new(module_path: impl AsRef<Path>, filter: PyFuncFilter) -> Self {
        let module_path = module_path.as_ref().to_path_buf();
        let functions = load_functions(&module_path, &filter);

        Self {
            functions,
            module_path,
            filter,
        }
    }

    pub(crate) fn reload(&mut self) {
        self.functions = load_functions(&self.module_path, &self.filter);
    }

    pub(crate) fn get_function(&self, key: FunctionKey) -> Option<&(PathBuf, PyFuncRepr)> {
        self.functions.get(key)
    }

    pub(crate) fn get_all_functions(
        &self,
    ) -> impl Iterator<Item = (FunctionKey, &(PathBuf, PyFuncRepr))> {
        self.functions.iter()
    }

    pub(crate) fn total_count(&self) -> usize {
        self.functions.len()
    }
}

fn load_functions(
    module_path: impl AsRef<Path>,
    filter: &PyFuncFilter,
) -> SlotMap<FunctionKey, (PathBuf, PyFuncRepr)> {
    let mut function_map = SlotMap::with_key();

    py::process_py_module(module_path.as_ref(), Some(filter))
        .into_iter()
        .flat_map(|(path, funcs)| funcs.into_iter().map(move |func| (path.clone(), func)))
        .for_each(|value| {
            function_map.insert(value);
        });

    function_map
}
