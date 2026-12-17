//! The reports about `local` values that would be kept.

use asterion_diag::{Location, Report};
use asterion_resolve::LocalId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::modes::values;
use crate::modes::values::{Limit, Problem, Reason, Use};
use crate::types::ty::Ty;

impl Checker<'_, '_> {
    /// Reports where a `local` value would be kept. Code with other mistakes is not looked at,
    /// because it is not known what its calls do with their arguments.
    pub(crate) fn check_modes(&mut self) {
        if self.diagnostics.has_errors() {
            return;
        }
        for problem in values::problems(self.body, &self.found.passed) {
            let report = self.kept(problem);
            self.report(report);
        }
    }

    fn variable_name(&self, local: LocalId) -> String {
        self.text(self.body.locals[local].name)
    }

    fn kept(&self, Problem { limit, how }: Problem) -> Report {
        let name = self.variable_name(limit.variable);
        let what = match limit.reason {
            Reason::Parameter => format!("`{name}` is `local`"),
            Reason::Uses => format!("this closure uses `{name}`, which is `local`"),
            Reason::Shares => format!("this closure shares the variable `{name}`"),
        };
        let consequence = match how {
            Use::Returned => "it cannot be returned".to_owned(),
            Use::Stored => "it cannot be put into another value".to_owned(),
            Use::Passed => "it cannot be passed to a parameter that may keep it".to_owned(),
            Use::Ordinary => "it cannot be used where any value can be kept".to_owned(),
            Use::Resumed => "it cannot be given to `resume`".to_owned(),
            Use::Assigned(variable) => {
                let variable = self.variable_name(variable);
                format!("it cannot be put into `{variable}`, which holds values that may be kept")
            }
            Use::Leaves if limit.reason == Reason::Shares => {
                format!("it cannot leave the block of `{name}`")
            }
            Use::Leaves => "it cannot leave the code that it was passed to".to_owned(),
        };
        let rule = match (limit.reason, how) {
            (Reason::Shares, _) => SpecRule::MODE_20,
            (_, Use::Leaves) => SpecRule::MODE_04,
            (Reason::Parameter | Reason::Uses, _) => SpecRule::MODE_05,
        };
        let place = Location::node(self.item, limit.node);
        let report = Report::new(rule, place, format!("{what}, so {consequence}"));
        match self.advice_to_keep(limit) {
            Some(advice) => report.note(advice),
            None => report,
        }
    }

    fn advice_to_keep(&self, limit: Limit) -> Option<String> {
        let name = self.variable_name(limit.variable);
        if limit.reason == Reason::Shares {
            let advice = format!(
                "to use the value that `{name}` has now, copy it first, as in `let now = {name}`"
            );
            return Some(advice);
        }
        let ty = self.found.locals.get(&limit.variable)?;
        let Ty::Function(_) = self.unifier.get(*ty) else {
            return None;
        };
        let advice = format!(
            "a function that is passed is `local`; write `kept` before the type of `{name}` to \
             keep it"
        );
        Some(advice)
    }
}
