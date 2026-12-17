//! Checks that the types in the code implement the traits that functions ask for (TYP-20).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{BinaryOperator, Expr, ExprId};
use asterion_span::UnorderedSet;
use asterion_spec::SpecRule;

use crate::checked::{Evidence, Use};
use crate::checker::Checker;
use crate::found::UseAt;
use crate::traits::associated::WithoutTrait;
use crate::traits::search;
use crate::traits::search::{Missing, Need, Search};
use crate::types::ty::Ty;

impl Checker<'_, '_> {
    /// Finds out how all type arguments implement the traits that are needed.
    pub(crate) fn check_evidence(&mut self) {
        let mut reported = UnorderedSet::default();
        let mut functions = mem::take(&mut self.found.functions);
        for UseAt { id, used } in &mut functions {
            let Some(signature) = (self.context.signatures)(used.item) else {
                continue;
            };
            let mut evidence = Vec::new();
            for need in search::needs(signature, &self.context) {
                let found = self.evidence(used, need);
                let place = (used.node, need.parameter, need.of);
                let known = WithoutTrait {
                    node: used.node,
                    of: need.of,
                };
                if let Err(missing) = &found
                    && !self.without_trait.contains(&known)
                    && reported.insert(place)
                    && let Some(report) = self.missing_trait(*id, used, need, missing)
                {
                    self.report(report);
                }
                evidence.push(found.unwrap_or(Evidence::Error));
            }
            used.evidence = evidence.into();
        }
        self.found.functions = functions;
    }

    fn evidence(&mut self, used: &Use, need: Need) -> Result<Evidence, Missing> {
        let Some(ty) = used.arguments.get(need.parameter) else {
            return Ok(Evidence::Error);
        };
        if self.unifier.error_in(*ty).is_some() {
            return Ok(Evidence::Error);
        }
        Search::new(self.context, self.signature, &mut self.unifier).find(*ty, need.of)
    }

    fn missing_trait(
        &self,
        id: ExprId,
        used: &Use,
        need: Need,
        missing: &Missing,
    ) -> Option<Report> {
        let signature = (self.context.signatures)(used.item)?;
        let place = self.place(used.node);
        let Missing::Implementation { ty, of } = *missing else {
            return Some(Report::new(SpecRule::ARC_20, place, search::TOO_LARGE));
        };
        let writer = self.writer();
        let (text, trait_name) = (writer.text(ty), self.text(of.name));
        let message = format!("`{text}` does not implement `{trait_name}`");
        let content = &self.body.expressions[id].content;
        let is_operator = matches!(content, Expr::Binary { .. } | Expr::Unary { .. });
        let own = self.context.program().item(self.item);
        let is_derived = own.is_some_and(|item| item.is_derived);
        let rule = if is_derived {
            SpecRule::TYP_25
        } else if is_operator {
            SpecRule::TYP_23
        } else if matches!(content, Expr::Display(_)) {
            SpecRule::EXP_28
        } else {
            SpecRule::TYP_20
        };
        if let Expr::Binary {
            operator: BinaryOperator::Range | BinaryOperator::RangeInclusive,
            ..
        } = content
        {
            let message = format!("ranges are only for whole numbers, and not for `{text}`");
            return Some(Report::new(SpecRule::EXP_19, place, message));
        }
        let mut report = Report::new(rule, place, message);
        let whole = used.arguments.get(need.parameter);
        let whole = whole.map(|whole| self.unifier.resolve(*whole));
        if let Some(whole) = whole.filter(|whole| *whole != ty || need.of != of) {
            let (whole, wanted) = (writer.text(whole), self.text(need.of.name));
            report = report.note(format!("so `{whole}` does not implement `{wanted}` either"));
        }
        if let Ty::Param(parameter) = *self.unifier.get(ty) {
            report = report.note(self.how_to_ask_for(parameter, of));
        } else if self.context.is_hidden(of) {
            report = report.note(self.hidden(of));
        } else if signature.enclosing.is_none()
            && let Some(generic) = signature.generics.get(need.parameter)
        {
            let (function, parameter) = (self.text(used.item.name), self.text(generic.name));
            report = report.note(format!(
                "`{function}` needs this for its type parameter `{parameter}`"
            ));
        }
        Some(report)
    }
}
