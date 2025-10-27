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
        let has_required = self.required_decorators.is_empty()
            || self.required_decorators.iter().any(|req| {
                def.decorator_list
                    .iter()
                    .filter_map(Self::get_decorator_name)
                    .any(|name| name == req.as_str())
            });

        let has_excluded = self.excluded_decorators.iter().any(|excl| {
            def.decorator_list
                .iter()
                .filter_map(Self::get_decorator_name)
                .any(|name| name == excl.as_str())
        });

        has_required && !has_excluded
    }

    fn get_decorator_name(dec: &Expr) -> Option<&str> {
        match dec {
            Expr::Call(expr) => match &*expr.func {
                Expr::Name(name) => Some(name.id.as_str()),
                _ => None,
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context, Result, anyhow};
    use rstest::{fixture, rstest};
    use rustpython_parser::{Parse, ast};

    #[rstest]
    #[case::matches_with_required(
        PyFuncFilter::new().with_decorator("exec_task"),
        func_with_exec_task_decorator(),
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
    #[case::excludes_decorator(
        PyFuncFilter::new().without_decorator("skip_me"),
        func_with_skip_task_decorator(),
        false
    )]
    #[case::does_not_exclude_other_decorators(
        PyFuncFilter::new().without_decorator("skip_me"),
        func_with_exec_task_decorator(),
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
    fn func_with_exec_task_decorator() -> String {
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
