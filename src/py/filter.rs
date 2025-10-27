use rustpython_parser::ast::{Expr, StmtFunctionDef};

#[derive(Default)]
pub(crate) struct PyFuncFilter {
    required_decorators: Vec<String>,
    excluded_decorators: Vec<String>,
}

impl PyFuncFilter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn with_decorator(mut self, name: impl Into<String>) -> Self {
        self.required_decorators.push(name.into());
        self
    }

    pub(crate) fn without_decorator(mut self, name: impl Into<String>) -> Self {
        self.excluded_decorators.push(name.into());
        self
    }

    pub(crate) fn matches(&self, def: &StmtFunctionDef) -> bool {
        let function_decorator_names = def
            .decorator_list
            .iter()
            .filter_map(|dec| {
                if let Expr::Call(expr) = dec {
                    if let Expr::Name(ref name) = *expr.func {
                        Some(name.id.as_str())
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();

        let has_required_decorator = self.decorator_names.is_empty()
            || self.decorator_names.iter().any(|req_dec| {
            function_decorator_names.iter().any(|&func_dec| func_dec == req_dec)
        });

        let has_excluded_decorator = !self.exclude_decorators.is_empty()
            && self.exclude_decorators.iter().any(|excl_dec| {
            function_decorator_names.iter().any(|&func_dec| func_dec == excl_dec)
        });

        has_required_decorator && !has_excluded_decorator
    }
}