//! Types that code needs before the code after it says what they are (TYP-41).
//!
//! In `let mut best = None`, only a later `best = Some(user)` says what `best` can hold. If code
//! before that uses a field of it, the checker notes the place, goes on without the type, and looks
//! at the end what the whole code made of it. Then it checks the code again, and knows the type at
//! that place. Code that needs no such type is checked once.

use asterion_diag::{Diagnostics, Report};
use asterion_resolve::{Body, Primitive, Signature};
use asterion_span::{ItemId, NodeId, UnorderedMap};
use asterion_spec::SpecRule;

use crate::checked::{Checked, ClauseTypes};
use crate::checker::Checker;
use crate::code::closures::{Shares, Sharing};
use crate::code::effects::generics;
use crate::code::effects::resume::{Impossible, Resume};
use crate::code::literals::generic;
use crate::context::Context;
use crate::found::Found;
use crate::traits::functions;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::unify::{Origin, Unifier, VariableKind};

/// How many times the code of a declaration is checked at most, before the types that are still
/// not known are reported. Each time finds out at least one more.
const MOST: usize = 8;

/// What happens where a type is needed and not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Round {
    /// The place is noted.
    Looking,
    /// The place is noted, unless a position is used: then the value is an array, because nothing
    /// else has positions (EXP-42).
    WithArrays,
    /// It is reported, because nothing in the code says what it is.
    Last,
}

/// A place where a type is needed, and the type.
struct Place {
    node: NodeId,
    ty: TyId,
}

/// The types that were needed before they were known.
pub(crate) struct Rounds {
    round: Round,
    /// What earlier rounds found out about the types at these places.
    known: Vec<Place>,
    /// Where a type was needed in this round, and was not known.
    needed: Vec<Place>,
}

/// The code of a declaration, which each round checks from the start.
struct Code<'program, 'body> {
    context: Context<'program>,
    item: ItemId,
    signature: &'body Signature,
    body: &'body Body,
    clause_types: Vec<ClauseTypes>,
}

impl<'program, 'body> Code<'program, 'body> {
    fn checker(&self, types: Types, rounds: Rounds) -> Checker<'program, 'body> {
        let mut unifier = Unifier::with(types);
        unifier.numbers = generic::numbers(self.signature, &self.context);
        Checker {
            context: self.context,
            item: self.item,
            signature: self.signature,
            body: self.body,
            unifier,
            diagnostics: Diagnostics::default(),
            error: None,
            failed: None,
            found: Found::default(),
            results: Vec::new(),
            scopes: Vec::new(),
            needs: Vec::new(),
            bounded: Vec::new(),
            deferred: Vec::new(),
            resume: Resume::Impossible(Impossible::Outside),
            stops: Vec::new(),
            visible: Vec::new(),
            todos: Vec::new(),
            demands: Vec::new(),
            waiting: Vec::new(),
            without_trait: Vec::new(),
            numbers: Vec::new(),
            zero_divisions: Vec::new(),
            calculations: Vec::new(),
            choices: Vec::new(),
            clause_types: self.clause_types.clone(),
            lets: Vec::new(),
            within: Vec::new(),
            later: Vec::new(),
            held: Vec::new(),
            without_record: Vec::new(),
            rounds,
            makes_values: None,
            sharing: Sharing::of(self.body),
            shares: Shares::default(),
        }
    }
}

/// Checks the code of a function, a constant, or a test.
#[must_use]
pub fn check_body(
    item: ItemId,
    signature: &Signature,
    body: &Body,
    context: &Context<'_>,
) -> (Checked, Diagnostics) {
    let clause_types = generics::clause_types(signature, body, context);
    let extended = generics::with_clause_types(signature, &clause_types);
    let code = Code {
        context: *context,
        item,
        signature: &extended,
        body,
        clause_types,
    };
    let enclosing = code.signature.enclosing;
    let is_broken = enclosing
        .is_some_and(|enclosing| functions::is_in_broken_implementation(enclosing, context));
    let mut types = Types::default();
    let mut known = Vec::new();
    let mut round = Round::Looking;
    let mut count = 1;
    loop {
        let rounds = Rounds {
            round,
            known,
            needed: Vec::new(),
        };
        let mut checker = code.checker(types, rounds);
        if !is_broken {
            checker.declaration();
        }
        checker.decide();
        if checker.knows_enough() {
            let result = checker.finish();
            return (result, checker.diagnostics);
        }
        count += 1;
        let before = checker.rounds.known.len();
        (types, known) = checker.found_out();
        if count == MOST {
            round = Round::Last;
        } else if known.len() == before {
            round = match round {
                Round::Looking => Round::WithArrays,
                Round::WithArrays | Round::Last => Round::Last,
            };
        }
    }
}

impl Checker<'_, '_> {
    /// Whether nothing was needed that is not known. If arrays were assumed, their elements have
    /// to be known as well, because the messages of the last round say more about the others.
    fn knows_enough(&self) -> bool {
        let is_open = self.rounds.round == Round::WithArrays
            && self.error.is_none()
            && self.unifier.unknown().next().is_some();
        self.rounds.needed.is_empty() && !is_open
    }

    /// Finds out what the unknown type `ty` of the code at `node` is, because the code needs to
    /// know it now: from the body of a closure that waits, or from the code after it.
    pub(crate) fn find_out(&mut self, ty: TyId, node: NodeId) {
        self.check_closures_for(ty);
        if self.unifier.kind(ty) == Some(VariableKind::Any)
            && let Some(known) = self.rounds.known.iter().find(|place| place.node == node)
        {
            // If it does not fit, the code after it is reported.
            let _is_possible = self.unifier.unify(ty, known.ty);
        }
    }

    /// Makes the unknown type `ty` an array, whose elements the code at `node` uses by their
    /// position, if nothing else says what it is. Returns the type of the elements.
    pub(crate) fn find_out_array(&mut self, ty: TyId, node: NodeId) -> Option<TyId> {
        if self.rounds.round != Round::WithArrays {
            return None;
        }
        let element = self.unknown_element(node);
        let array = self.unifier.types.add(Ty::Array(element));
        self.unifier.unify(ty, array).is_ok().then_some(element)
    }

    /// Notes that the type `ty` of the code at `node` is needed and not known, unless this is the last
    /// round, in which that is reported.
    pub(crate) fn is_noted(&mut self, node: NodeId, ty: TyId) -> bool {
        let is_noted = self.rounds.round != Round::Last;
        if is_noted {
            self.rounds.needed.push(Place { node, ty });
        }
        is_noted
    }

    /// Says that the type `ty` of the code at `node` is not known, where `need` says why it has to
    /// be, as in ` before it is called`. Returns a type for the code to go on with.
    pub(crate) fn needs_type(
        &mut self,
        rule: SpecRule,
        node: NodeId,
        ty: TyId,
        need: &str,
    ) -> TyId {
        if self.is_noted(node, ty) {
            return self
                .unifier
                .variable(VariableKind::Any, Origin::Element, node);
        }
        // It would have been known if everything had been found.
        if let Some(error) = self.failed {
            let poison = self.poison(error);
            let _is_possible = self.unifier.unify(ty, poison);
            return poison;
        }
        let report = if let Some(report) = self.unknown_parameter(rule, node, ty, need) {
            report
        } else {
            let message = format!("the type of this has to be known{need}");
            let report = Report::new(rule, self.place(node), message);
            self.with_annotation(report, node, ty)
        };
        let error = self.report(report);
        let poison = self.poison(error);
        // Other code that needs the same type is not a mistake of its own.
        let _is_possible = self.unifier.unify(ty, poison);
        poison
    }

    /// The types that were needed and that the whole code says something about, after those from
    /// before.
    fn found_out(&self) -> (Types, Vec<Place>) {
        let mut types = Types::default();
        let mut done = UnorderedMap::default();
        let mut found = Vec::new();
        for place in self.rounds.known.iter().chain(&self.rounds.needed) {
            let is_known = self.unifier.variables_in(place.ty).is_empty()
                && !self.unifier.is(place.ty, Primitive::Never);
            if is_known
                && let Ok(ty) = self.unifier.finish(place.ty, &mut types, &mut done, 0)
                && !types.has_error(ty)
            {
                let node = place.node;
                found.push(Place { node, ty });
            }
        }
        (types, found)
    }
}
