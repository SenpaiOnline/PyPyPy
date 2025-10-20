use crate::py::types::{Argument, Decorator, DecoratorArgument, PyArgumentSpec, PyFuncRepr};

#[derive(Debug, Default)]
pub(crate) struct PyFuncReprBuilder {
    name: String,
    arguments: Vec<Argument>,
    decorators: Vec<Decorator>,
}

impl PyFuncReprBuilder {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    pub(crate) fn argument(&mut self, name: impl Into<String>, typed_value: PyArgumentSpec) {
        self.arguments.push(Argument {
            name: name.into(),
            spec: typed_value,
        });
    }

    pub(crate) fn decorator(&mut self, name: impl Into<String>, args: Vec<DecoratorArgument>) {
        self.decorators.push(Decorator {
            name: name.into(),
            args,
        });
    }

    pub(crate) fn build(self) -> PyFuncRepr {
        PyFuncRepr {
            name: self.name,
            arguments: self.arguments,
            decorators: self.decorators,
        }
    }
}
