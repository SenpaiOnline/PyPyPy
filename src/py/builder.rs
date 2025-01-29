use crate::py::types::{Argument, Decorator, DecoratorArgument, PyFuncRepr, PyType};

#[derive(Debug, Default)]
pub struct PyFuncReprBuilder {
    name: String,
    arguments: Vec<Argument>,
    decorators: Vec<Decorator>,
}

impl PyFuncReprBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    pub fn argument(&mut self, name: impl Into<String>, typed_value: PyType) {
        self.arguments.push(Argument {
            name: name.into(),
            typed_value,
        });
    }

    pub fn decorator(&mut self, name: impl Into<String>, args: Vec<DecoratorArgument>) {
        self.decorators.push(Decorator {
            name: name.into(),
            args,
        });
    }

    pub fn build(self) -> PyFuncRepr {
        PyFuncRepr {
            name: self.name,
            arguments: self.arguments,
            decorators: self.decorators,
        }
    }
}
