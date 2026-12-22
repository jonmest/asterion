//! Several effects that one call has and the code around it does not say (EFF-06).

use asterion_diag::{Difference, Item, List, Part, Report, Side};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::scopes::{Limit, Need};
use crate::traits::functions;
use crate::types::headline;
use crate::types::ty::TyId;

impl Checker<'_, '_> {
    /// Reports the effects in `missing`, which `need` has and the type of the function around it
    /// does not: one alone in a sentence, and several with the effects that the type has.
    pub(crate) fn report_missing_effects(&mut self, missing: &[TyId], need: &Need) {
        let is_signature = matches!(need.limit, Limit::Signature);
        if missing.len() < 2
            || !is_signature
            || functions::trait_function(self.item, self.signature, &self.context).is_some()
        {
            for effect in missing {
                self.report_missing_effect(*effect, need);
            }
            return;
        }
        let writer = self.writer();
        let texts: Vec<_> = missing.iter().map(|effect| writer.text(*effect)).collect();
        let known = writer.effects(need.to);
        let subject = match need.performed.name {
            Some(name) => format!("`{}`", self.text(name)),
            None => "this".to_owned(),
        };
        let function = self.text(self.item.name);
        let quoted: Vec<_> = texts.iter().map(|text| format!("`{text}`")).collect();
        let message = format!(
            "{subject} has the effects {}, but the type of `{function}` does not say so",
            headline::listed(&quoted)
        );
        let place = self.place(need.performed.node);
        let report = Report::new(SpecRule::EFF_06, place, message);
        let all: Vec<_> = known.iter().chain(&texts).cloned().collect();
        let advice = format!(
            "write `does {}` after the type of the result",
            all.join(", ")
        );
        if known.is_empty() {
            self.report(report.note(advice));
            return;
        }
        let item = |only, text: &String| Item {
            only,
            part: Part::Same(text.clone()),
        };
        let items = known.iter().map(|text| item(None, text));
        let extra = texts.iter().map(|text| item(Some(Side::Actual), text));
        let effects = Part::List(List {
            open: "does ".to_owned(),
            items: items.chain(extra).collect(),
            close: String::new(),
        });
        let difference = Difference::new(effects, None);
        self.report(report.difference(difference).note(advice));
    }
}
