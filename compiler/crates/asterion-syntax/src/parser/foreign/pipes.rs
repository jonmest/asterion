//! What can follow `|>` and where `_` can stand in an expression. The message shows what was meant with
//! the code that is written here.

use asterion_spec::SpecRule;

use crate::parser::Parser;
use crate::{SyntaxFix, SyntaxKind};

impl Parser<'_> {
    /// Reports the `.`, `(`, or `[` here after a pipeline that begins at the token `start`.
    pub(crate) fn report_more_after_stage(&mut self, start: usize) {
        let pipeline = self.part_from(start);
        let is_name = self.at(SyntaxKind::Dot) && self.nth(1) == SyntaxKind::LowerIdent;
        if !is_name {
            let message = "after `|>` stands a name, one call, or code in parentheses, as in \
                           `x |> (f(y)(z))`";
            return self.error(SpecRule::GRM_16, message);
        }
        let name = self.input.text(self.position + 1);
        let written = self.shown(pipeline).map(|text| format!("({text})"));
        let shown = written.as_deref().unwrap_or("(x |> f)");
        let message =
            format!("a pipeline before `.{name}` needs parentheses: write `{shown}.{name}`");
        let fix = written.map(|written| SyntaxFix::to(&written, self.range_of(pipeline)));
        self.error_about(SpecRule::GRM_16, pipeline, message, fix);
    }

    /// Reports a closure without parentheses after `|>`, which was read from `start` on. It would take
    /// the rest of the pipeline into its own code (GRM-12).
    pub(crate) fn report_closure_after_pipe(&mut self, start: usize) {
        let closure = self.part_from(start);
        let written = self.shown(closure).map(|text| format!("({text})"));
        let shown = written.as_deref().unwrap_or("(fn(n) n + 1)");
        let message = format!("a closure after `|>` needs parentheses: write `|> {shown}`");
        let fix = written.map(|written| SyntaxFix::to(&written, self.range_of(closure)));
        self.error_about(SpecRule::GRM_12, closure, message, fix);
    }

    /// Reports a `_` that is not a whole argument of a call (GRM-16).
    pub(crate) fn report_gap_outside_call(&mut self) {
        let is_ignored = self.nth(1) == SyntaxKind::Eq;
        let message = if is_ignored {
            "a value that is not needed is given to `_` with `let`, as in `let _ = f(x)`".to_owned()
        } else if self.nth(1) == SyntaxKind::Dot && self.nth(2) == SyntaxKind::LowerIdent {
            let name = self.input.text(self.position + 2);
            let call = match (self.nth(3), self.nth(4)) {
                (SyntaxKind::LParen, SyntaxKind::RParen) => "()",
                (SyntaxKind::LParen, _) => "(...)",
                _ => "",
            };
            format!(
                "`_` stands only for a whole argument of a call, as in `f(_, 1)`; write a closure, as in \
                 `fn(value) value.{name}{call}`"
            )
        } else {
            "`_` stands only for a whole argument of a call, as in `f(_, 1)`; elsewhere, write a \
             closure, as in `fn(value) value + 1`"
                .to_owned()
        };
        self.error(SpecRule::GRM_16, message);
    }
}
