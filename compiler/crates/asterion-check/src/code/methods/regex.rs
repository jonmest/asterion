//! The check of a pattern written in a `regex"..."` tag (PRG-51).

use asterion_resolve::{Argument, Expr, Literal};

use crate::checker::Checker;
use crate::code::calls::Callable;

impl Checker<'_, '_> {
    /// The mistake in the pattern of a `regex"..."` tag with no values, if there is one (PRG-51).
    pub(super) fn regex_template_problem(
        &self,
        callable: &Callable,
        arguments: &[Argument],
    ) -> Option<String> {
        let item = callable.item?;
        let modules = self.context.program().modules;
        if modules.path_of(item.file).as_deref() != Some("std/regex")
            || self.context.text(item.name) != "regex"
        {
            return None;
        }
        let [fragments, values] = arguments else {
            return None;
        };
        let Expr::List {
            elements,
            rest: None,
        } = &self.body.expressions[fragments.value].content
        else {
            return None;
        };
        let Expr::List {
            elements: given, ..
        } = &self.body.expressions[values.value].content
        else {
            return None;
        };
        if !given.is_empty() || elements.len() != 1 {
            return None;
        }
        let first = *elements.first()?;
        let Expr::Literal(Literal::String(text)) = self.body.expressions[first].content else {
            return None;
        };
        let pattern = self.context.text(text);
        let problem = regex_syntax::parse(&pattern).err()?;
        Some(format!(
            "`{pattern}` is not a valid regular expression: {problem}"
        ))
    }
}
