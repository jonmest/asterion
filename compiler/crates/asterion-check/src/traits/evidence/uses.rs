//! Finds the traits that the types in the code do not implement (TYP-20).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{
    Argument, BinaryOperator, Expr, ExprId, Item, PackageId, Primitive, Signature, SignatureKind,
    Visibility,
};
use asterion_span::{ItemId, NodeId, Symbol, UnorderedMap, UnorderedSet};
use asterion_spec::SpecRule;

use super::absent::Absent;
use crate::checked::{Evidence, Placed, Use};
use crate::checker::Checker;
use crate::code::effects::generics;
use crate::found::{PlacedAt, UseAt};
use crate::traits::associated::WithoutTrait;
use crate::traits::calls::Within;
use crate::traits::named;
use crate::traits::search;
use crate::traits::search::{Missing, Need, Search};
use crate::types::ty::{Associated, Ty, TyId};

/// A secret has no text for people and no JSON on purpose (PRG-33).
const HOW_TO_WRITE_A_SECRET: &str = "a secret is never written without being asked for: \
     `secret.reveal()` gives the value for the one place that needs it, a field of a log shows \
     `***` in its place, and for all others, leave the field out";

impl Checker<'_, '_> {
    /// Finds out how all type arguments implement the traits that are needed.
    pub(crate) fn check_evidence(&mut self) {
        let mut reported = UnorderedSet::default();
        let mut functions = mem::take(&mut self.found.functions);
        let mut absent = Vec::new();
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
                let (found, missing) = match found {
                    Ok(found) => (found, None),
                    Err(missing) => (Evidence::Error, Some(missing)),
                };
                evidence.push(found);
                if let Some(missing) = missing
                    && !self.without_trait.contains(&known)
                    && reported.insert(place)
                {
                    let used = used.clone();
                    absent.push(Absent {
                        id: *id,
                        used,
                        need,
                        missing,
                    });
                }
            }
            used.evidence = evidence.into();
        }
        self.found.functions = functions;
        absent.retain(|one| !self.follows_from_failed_trait(&one.missing));
        self.report_absent(&absent);
        self.check_operation_evidence();
        self.check_named();
    }

    /// Notes what each call of `assert` from the prelude calls when its condition is false, so
    /// that the message says which assertion it is and, for a comparison of values that implement
    /// `Debug`, what they are (MOD-23). The same for `panic` outside of the standard library, so
    /// that the message says where it is (MODE-26).
    pub(crate) fn note_placed_calls(&mut self) {
        self.note_placed_library_calls();
        let assert = self.context.prelude_function("assert");
        let panic = self.context.prelude_function("panic");
        let modules = self.context.program().modules;
        let is_library = modules.package_of(self.item.file) == PackageId::LIBRARY;
        let mut calls = Vec::new();
        for (id, expr) in self.body.expressions.iter() {
            if let Expr::Call {
                function,
                arguments,
            } = &expr.content
                && let Expr::Function(item) = self.body.expressions[*function].content
                && let [Argument { value, .. }] = &arguments[..]
            {
                calls.push((id, item, *value));
            }
        }
        for (id, item, argument) in calls {
            let node = self.node(id);
            let placed = if Some(item) == assert {
                self.assertion(argument, node)
            } else if Some(item) == panic && !is_library {
                self.plain_use("panic_at", node).map(Placed::Panic)
            } else {
                None
            };
            if let Some(placed) = placed {
                self.found.placed.push(PlacedAt { id, placed });
            }
        }
    }

    /// Whether this is the code of a test, or of a test file, which a program leaves out.
    fn is_in_test(&self) -> bool {
        let modules = self.context.program().modules;
        matches!(self.signature.kind, SignatureKind::Test) || modules.is_test_file(self.item.file)
    }

    /// Reports a use of `assert_panics` or `forall` outside of a test and of a test file, because a
    /// program cannot catch a panic (MOD-30, MOD-25).
    pub(crate) fn check_test_only_functions(&mut self) {
        if self.is_in_test() {
            return;
        }
        let modules = self.context.program().modules;
        let mut reports = Vec::new();
        for UseAt { used, .. } in &self.found.functions {
            let is_library = modules.package_of(used.item.file) == PackageId::LIBRARY;
            let module = modules.path_of(used.item.file);
            let name = self.text(used.item.name);
            let rule = match (module.as_deref(), name.as_str()) {
                (Some("std/testing"), "assert_panics") => SpecRule::MOD_30,
                (Some("std/property"), "forall") => SpecRule::MOD_25,
                _ => continue,
            };
            if is_library {
                let message = format!("`{name}` can only be used in a test");
                let report = Report::new(rule, self.place(used.node), message);
                reports.push(
                    report.note(
                        "a program cannot catch a panic; call it in a `test` or in a test file",
                    ),
                );
            }
        }
        for report in reports {
            self.report(report);
        }
    }

    /// Notes the calls of functions of the standard library that stop the program on behalf of
    /// their caller, such as `expect`, so that the message says where the call is (MODE-26). Such
    /// a function has a twin in the same file, with the name of the function and `_at` after it,
    /// and the place as its first parameter. The twin has the same type parameters, and only its
    /// module can use it: a function that programs can call is another one, such as `transaction_at`.
    fn note_placed_library_calls(&mut self) {
        let modules = self.context.program().modules;
        if modules.package_of(self.item.file) == PackageId::LIBRARY {
            return;
        }
        // A function that is called by name is used by the expression of its name, and the twin
        // belongs to the call.
        let mut calls = UnorderedMap::default();
        for (call, expr) in self.body.expressions.iter() {
            if let Expr::Call { function, .. } = &expr.content {
                calls.insert(*function, call);
            }
        }
        let mut twins = Vec::new();
        for UseAt { id, used } in &self.found.functions {
            if modules.package_of(used.item.file) != PackageId::LIBRARY {
                continue;
            }
            let name = format!("{}_at", self.text(used.item.name));
            let twin = ItemId {
                file: used.item.file,
                name: self.context.program().symbols.intern(&name),
                earlier_duplicates: 0,
            };
            let declared = self.context.program().item(twin);
            if declared.is_some_and(|item| item.visibility == Visibility::Private) {
                let twin = Use {
                    item: twin,
                    ..used.clone()
                };
                twins.push(PlacedAt {
                    id: calls.get(id).copied().unwrap_or(*id),
                    placed: Placed::Library(twin),
                });
            }
        }
        self.found.placed.extend(twins);
    }

    /// What a call of `assert` calls when its condition is false.
    fn assertion(&mut self, condition: ExprId, node: NodeId) -> Option<Placed> {
        let compared = self.compared_type(condition);
        match compared.and_then(|ty| self.shown(ty, node)) {
            Some(used) => Some(Placed::Comparison(used)),
            None => self
                .plain_use("assertion_failed", node)
                .map(Placed::Assertion),
        }
    }

    /// The use of a function of the prelude without type parameters.
    fn plain_use(&self, name: &str, node: NodeId) -> Option<Use> {
        let item = self.context.prelude_function(name)?;
        Some(Use {
            item,
            arguments: Box::default(),
            evidence: Box::default(),
            node,
        })
    }

    /// The type of the values that a condition compares, if it is a comparison.
    fn compared_type(&self, condition: ExprId) -> Option<TyId> {
        let Expr::Binary { operator, left, .. } = self.body.expressions[condition].content else {
            return None;
        };
        let is_comparison = matches!(
            operator,
            BinaryOperator::Equal
                | BinaryOperator::NotEqual
                | BinaryOperator::Less
                | BinaryOperator::LessOrEqual
                | BinaryOperator::Greater
                | BinaryOperator::GreaterOrEqual
        );
        is_comparison.then(|| self.found.type_of(left)).flatten()
    }

    /// The use of the function that shows two values of a type in the message of an assertion, if
    /// the type implements `Debug`.
    fn shown(&mut self, ty: TyId, node: NodeId) -> Option<Use> {
        let ty = self.unifier.resolve(ty);
        let is_known = self.unifier.error_in(ty).is_none()
            && !matches!(
                self.unifier.get(ty),
                Ty::Variable(_) | Ty::Primitive(Primitive::Never)
            );
        let function = if self.is_in_test() {
            "comparison_in_test_failed"
        } else {
            "comparison_failed"
        };
        let item = self.context.prelude_function(function)?;
        let debug = self.context.prelude_trait("Debug")?;
        if !is_known {
            return None;
        }
        let found = Search::new(self.context, self.signature, &mut self.unifier).find(ty, debug);
        let evidence = found.ok().filter(|found| *found != Evidence::Error)?;
        Some(Use {
            item,
            arguments: [ty].into(),
            evidence: [evidence].into(),
            node,
        })
    }

    /// The bounds of the types and effects that the code names or creates values of (TYP-20).
    fn check_named(&mut self) {
        let all = mem::take(&mut self.found.named);
        let within = Within {
            signature: self.signature,
            clauses: &self.clause_types,
        };
        let reports = named::check(&all, self.item, within, &mut self.unifier, &self.context);
        for report in reports {
            self.report(report);
        }
    }

    /// The same for operations with type parameters of their own (EFF-02).
    fn check_operation_evidence(&mut self) {
        let mut operations = mem::take(&mut self.found.operations);
        for used in &mut operations {
            let Some(declared) = self.context.effect(used.effect) else {
                continue;
            };
            let mut all = declared.operations.iter();
            let Some(operation) = all.find(|operation| operation.name == used.name) else {
                continue;
            };
            let first = generics::first_of(declared.signature, used.name);
            let mut evidence = Vec::new();
            for need in generics::needs_of(&operation.generics, first, &self.context) {
                let ty = used.arguments.get(need.parameter).copied();
                let found = match ty {
                    Some(ty) if self.unifier.error_in(ty).is_none() => {
                        Search::new(self.context, self.signature, &mut self.unifier)
                            .find(ty, need.of)
                    }
                    Some(_) | None => Ok(Evidence::Error),
                };
                if let Err(missing) = &found {
                    let generic = operation.generics.get(need.parameter - first);
                    let generic = generic.map(|generic| generic.name);
                    let report = self.missing_for_operation(used.node, missing, generic);
                    self.report(report);
                }
                evidence.push(found.unwrap_or(Evidence::Error));
            }
            used.evidence = evidence.into();
        }
        self.found.operations = operations;
    }

    fn missing_for_operation(
        &self,
        node: NodeId,
        missing: &Missing,
        generic: Option<Symbol>,
    ) -> Report {
        let place = self.place(node);
        let Missing::Implementation { ty, of } = *missing else {
            return Report::new(missing.rule(), place, missing.message());
        };
        let (text, trait_name) = (self.writer().text(ty), self.text(of.name));
        let message = format!("`{text}` does not implement `{trait_name}`");
        let mut report = Report::new(SpecRule::TYP_20, place, message);
        if let Ty::Param(parameter) = *self.unifier.get(ty) {
            report = report.note(self.how_to_ask_for(parameter, &[of]));
            report = self.with_bounds_to_add(report, parameter, &[of]);
        } else if let Some(generic) = generic {
            let generic = self.text(generic);
            report = report.note(format!(
                "the operation needs this for its type parameter `{generic}`"
            ));
        }
        report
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

    /// The report about a trait that is missing. `together` are the traits that the code needs of
    /// the same type parameter.
    pub(super) fn missing_trait(&self, absent: &Absent, together: &[ItemId]) -> Option<Report> {
        let Absent {
            id,
            used,
            need,
            missing,
        } = absent;
        let (id, need) = (*id, *need);
        let signature = (self.context.signatures)(used.item)?;
        let place = self.place(used.node);
        let Missing::Implementation { ty, of } = *missing else {
            return Some(Report::new(missing.rule(), place, missing.message()));
        };
        let writer = self.writer();
        let (text, trait_name) = (writer.text(ty), self.text(of.name));
        let message = format!("`{text}` does not implement `{trait_name}`");
        let content = &self.body.expressions[id].content;
        let rule = self.rule_of_missing(content);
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
            report = self.with_bounds_to_add(report, parameter, together);
        }
        let note = self.why_needed(ty, of, together, || {
            self.what_needs(used.item, signature, need, of)
        });
        Some(match note {
            Some(note) => report.note(note),
            None => report,
        })
    }

    /// What to do about a type without a trait, or else what `needs` says about why it needs one.
    fn why_needed(
        &self,
        ty: TyId,
        of: ItemId,
        together: &[ItemId],
        needs: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        match *self.unifier.get(ty) {
            Ty::Param(parameter) => Some(self.how_to_ask_for(parameter, together)),
            Ty::Associated(associated) => self.how_to_ask_for_associated(associated, of),
            Ty::Named(item, _)
                if Some(item) == self.context.module_type("std/secret", "Secret") =>
            {
                Some(HOW_TO_WRITE_A_SECRET.to_owned())
            }
            Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Variable(_)
            | Ty::Error(_) => needs(),
        }
    }

    /// The rule that the code breaks whose type does not implement a trait.
    fn rule_of_missing(&self, content: &Expr) -> SpecRule {
        let own = self.context.program().item(self.item);
        if own.is_some_and(Item::is_derived) {
            SpecRule::TYP_25
        } else if matches!(content, Expr::Binary { .. } | Expr::Unary { .. }) {
            SpecRule::TYP_23
        } else if matches!(content, Expr::Display(_)) {
            SpecRule::EXP_28
        } else {
            SpecRule::TYP_20
        }
    }

    /// Why a type that is not a type parameter has to implement a trait.
    fn what_needs(
        &self,
        function: ItemId,
        signature: &Signature,
        need: Need,
        of: ItemId,
    ) -> Option<String> {
        if self.context.is_hidden(of) {
            return Some(self.hidden(of));
        }
        if signature.enclosing.is_some() {
            return None;
        }
        let generic = signature.generics.get(need.parameter)?;
        let (function, parameter) = (self.text(function.name), self.text(generic.name));
        Some(format!(
            "`{function}` needs this for its type parameter `{parameter}`"
        ))
    }

    /// How to ask for a trait of a type such as `I.Item`. A bound asks only of a type parameter,
    /// which a function can declare for it, but an implementation cannot (TYP-35).
    fn how_to_ask_for_associated(&self, associated: Associated, of: ItemId) -> Option<String> {
        if self.context.is_hidden(of) {
            return Some(self.hidden(of));
        }
        let Ty::Param(parameter) = *self.unifier.get(associated.of) else {
            return None;
        };
        let generic = self.signature.generics.get(parameter.position())?;
        let (name, by) = (self.text(generic.name), self.text(associated.by.name));
        let (item, of) = (self.text(associated.name), self.text(of.name));
        let own = self.context.program().item(self.item);
        if own.is_some_and(Item::is_derived) {
            return Some(format!(
                "`deriving` asks for traits only of type parameters, not of `{name}.{item}`; fix \
                 the type with a bound such as `{name}: {by}[{item} = i32]`, or write the \
                 implementation by hand for the types that need it"
            ));
        }
        // The type parameters of an implementation are those of its type (TYP-41).
        let outer = self
            .signature
            .enclosing
            .map_or(0, |enclosing| enclosing.generics);
        if parameter.position() < outer {
            return None;
        }
        // A name for the new type parameter that the declaration does not have yet.
        let taken: Vec<_> = self
            .signature
            .generics
            .iter()
            .map(|generic| self.text(generic.name))
            .collect();
        let free = ["T", "U", "V", "W", "X", "Y", "Z"]
            .into_iter()
            .find(|free| !taken.iter().any(|taken| taken == free))?;
        Some(format!(
            "write `{free}: {of}` and `{name}: {by}[{item} = {free}]` where `{name}` is declared"
        ))
    }
}
