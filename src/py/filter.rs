use crate::py::types::PyFuncRepr;
use rustpython_parser::ast::Expr;

#[derive(Default, Clone)]
pub(crate) struct PyFuncFilter {
    required_decorators: Vec<String>,
    excluded_decorators: Vec<String>,
    exclude_private: bool,
}

impl PyFuncFilter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn with_decorator(mut self, name: impl Into<String>) -> Self {
        self.required_decorators.push(name.into());
        self
    }

    #[cfg(test)]
    pub(crate) fn without_decorator(mut self, name: impl Into<String>) -> Self {
        self.excluded_decorators.push(name.into());
        self
    }

    pub(crate) fn exclude_private(mut self, exclude: bool) -> Self {
        self.exclude_private = exclude;
        self
    }

    #[cfg(test)]
    pub(crate) fn matches(&self, def: &rustpython_parser::ast::StmtFunctionDef) -> bool {
        self.matches_parts(def.name.as_str(), &def.decorator_list)
    }

    pub(crate) fn matches_parts(&self, fn_name: &str, decorator_list: &[Expr]) -> bool {
        self.matches_names(
            fn_name,
            decorator_list.iter().filter_map(Self::get_decorator_name),
        )
    }

    pub(crate) fn matches_repr(&self, func: &PyFuncRepr) -> bool {
        self.matches_names(
            &func.name,
            func.decorators.iter().map(|dec| dec.name.as_str()),
        )
    }

    fn matches_names<'a, I>(&self, fn_name: &str, decorator_names: I) -> bool
    where
        I: Iterator<Item = &'a str> + Clone,
    {
        let has_required_decorator = !self.required_decorators.is_empty()
            && self
                .required_decorators
                .iter()
                .any(|req| decorator_names.clone().any(|name| name == req.as_str()));

        if !self.required_decorators.is_empty() && !has_required_decorator {
            return false;
        }

        if self.exclude_private && !has_required_decorator && fn_name.starts_with('_') {
            return false;
        }

        let has_excluded = self
            .excluded_decorators
            .iter()
            .any(|excl| decorator_names.clone().any(|name| name == excl.as_str()));

        !has_excluded
    }

    fn get_decorator_name(dec: &Expr) -> Option<&str> {
        match dec {
            Expr::Name(name) => Some(name.id.as_str()),
            Expr::Attribute(attr) => Some(attr.attr.as_str()),
            Expr::Call(expr) => Self::get_decorator_name(&expr.func),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context, Result, anyhow};
    use rstest::{fixture, rstest};
    use rustpython_parser::ast::StmtFunctionDef;
    use rustpython_parser::{Parse, ast};

    #[rstest]
    #[case::matches_call_decorator(
        PyFuncFilter::new().with_decorator("exec_task"),
        func_with_exec_task_call(),
        true
    )]
    #[case::matches_bare_name_decorator(
        PyFuncFilter::new().with_decorator("exec_task"),
        "
@exec_task
def my_function():
    pass
".to_owned(),
        true
    )]
    #[case::matches_qualified_attribute_decorator(
        PyFuncFilter::new().with_decorator("exec_task"),
        "
@runner.exec_task()
def my_function():
    pass
".to_owned(),
        true
    )]
    #[case::does_not_match_without_required(
        PyFuncFilter::new().with_decorator("exec_task"),
        func_without_decorator(),
        false
    )]
    #[case::matches_all_when_no_decorator_is_specified(
        PyFuncFilter::new(),
        func_without_decorator(),
        true
    )]
    #[case::excludes_private_functions_when_enabled(
        PyFuncFilter::new().exclude_private(true),
        "
def _internal_helper():
    pass
".to_owned(),
        false
    )]
    #[case::excludes_decorator(
        PyFuncFilter::new().without_decorator("skip_me"),
        func_with_skip_task_decorator(),
        false
    )]
    #[case::does_not_exclude_other_decorators(
        PyFuncFilter::new().without_decorator("skip_me"),
        func_with_exec_task_call(),
        true
    )]
    fn test_decorator_filtering(
        #[case] filter: PyFuncFilter,
        #[case] source: String,
        #[case] expected: bool,
    ) -> Result<()> {
        let func_def = parse_function(&source)?;
        assert_eq!(filter.matches(&func_def), expected);
        Ok(())
    }

    fn parse_function(source: &str) -> Result<StmtFunctionDef> {
        let suite = ast::Suite::parse(source, "<test>")?;
        match suite
            .into_iter()
            .next()
            .context("No statements found in source")?
        {
            ast::Stmt::FunctionDef(func_def) => Ok(func_def),
            _ => Err(anyhow!("Expected function definition")),
        }
    }

    #[fixture]
    fn func_with_exec_task_call() -> String {
        textwrap::dedent(
            r#"
            @exec_task()
            def my_function():
                pass
        "#,
        )
    }

    #[fixture]
    fn func_with_skip_task_decorator() -> String {
        textwrap::dedent(
            r#"
            @skip_me()
            def my_function():
                pass
        "#,
        )
    }

    #[fixture]
    fn func_without_decorator() -> String {
        textwrap::dedent(
            r#"
            def my_function():
                pass
        "#,
        )
    }
}
