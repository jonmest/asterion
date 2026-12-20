//! The type parameters that functions need as text while the program runs (EFF-07).
//!
//! A handler is found by a key made of its effect and the type arguments of the effect, because
//! `State[i32]` and `State[String]` are different effects. A generic function whose keys depend on
//! a type parameter gets the text of what the parameter stands for as a hidden argument, as on
//! JavaScript. Only those functions get it: a function needs the text of a type parameter if one
//! of the effects of its code mentions the parameter, or if it passes the parameter on to a
//! function that needs its text. This goes on until nothing changes, because functions can call
//! each other in circles.
//!
//! The text of a row variable is its *mark*: the key under which the handlers that it stands for
//! are found (EFF-30). A function needs it if a closure in its code has effects of the variable,
//! because the closure can be called after the call that made it has ended.
//!
//! A row variable can also be part of a key, as `E` is in `Keep[Job[E]]`. Then the function needs
//! the text of the row that it stands for as well, which it gets after the texts and marks.

use asterion_core::{Body, Evidence, Expr, Program, Ty, Used};
use asterion_span::{ItemId, UnorderedMap};

/// The positions of the type parameters whose text each function gets.
#[derive(Debug, Default)]
pub(crate) struct Texts {
    all: UnorderedMap<ItemId, Vec<usize>>,
    /// The positions of the row variables whose text, not mark, each function gets.
    rows: UnorderedMap<ItemId, Vec<usize>>,
    /// Whether an effect of the program mentions a type that an implementation chooses. Only then
    /// do the objects of evidence carry real texts of their chosen types, and the functions that
    /// make such objects need the text of the type parameters that the objects depend on.
    is_chosen: bool,
}

impl Texts {
    /// What every function of a program needs. A function of a trait needs the text of one of
    /// its own type parameters if a function of an implementation of it does, because a call
    /// through the trait does not know which implementation it reaches.
    pub(crate) fn new(core: &Program) -> Self {
        let is_chosen = core.functions.iter().any(|function| {
            let rows = rows(&function.body);
            rows.into_iter().any(has_associated) || has_associated(&function.body.effects)
        });
        let mut texts = Texts {
            is_chosen,
            ..Texts::default()
        };
        let mut is_changed = true;
        while is_changed {
            is_changed = false;
            for function in &core.functions {
                let names = function.type_parameters.iter().enumerate();
                let needed = names.filter(|(_, name)| texts.needs(&function.body, name));
                let needed: Vec<usize> = needed.map(|(position, _)| position).collect();
                is_changed |= texts.add(function.id, &needed);
                let names = function.type_parameters.iter().enumerate();
                let rows = names.filter(|(_, name)| texts.needs_row(&function.body, name));
                let rows: Vec<usize> = rows.map(|(position, _)| position).collect();
                is_changed |= texts.add_rows(function.id, &rows);
            }
            let members = core.implementations.iter().flat_map(|of| &of.functions);
            for member in members {
                // The type parameters of the function of the trait after `Self` come after those
                // that the implementation chooses.
                let outer = member.used.types.len();
                let own = texts.of(member.used.function).iter();
                let own = own.filter_map(|position| position.checked_sub(outer));
                let needed: Vec<usize> = own.map(|position| position + 1).collect();
                is_changed |= texts.add(member.wanted, &needed);
            }
        }
        texts
    }

    /// Adds what a function needs, and says whether something is new.
    fn add(&mut self, function: ItemId, needed: &[usize]) -> bool {
        let mut all = self.of(function).to_vec();
        let count = all.len();
        all.extend_from_slice(needed);
        all.sort_unstable();
        all.dedup();
        let is_changed = all.len() > count;
        self.all.insert(function, all);
        is_changed
    }

    /// Adds the row variables whose text a function needs, and says whether something is new.
    fn add_rows(&mut self, function: ItemId, needed: &[usize]) -> bool {
        let mut all = self.rows_of(function).to_vec();
        let count = all.len();
        all.extend_from_slice(needed);
        all.sort_unstable();
        all.dedup();
        let is_changed = all.len() > count;
        self.rows.insert(function, all);
        is_changed
    }

    /// The positions of the row variables of a function whose text it gets, in their order.
    pub(crate) fn rows_of(&self, function: ItemId) -> &[usize] {
        self.rows.get(&function).map_or(&[], Vec::as_slice)
    }

    /// Whether code needs the text of the row that the row variable with this name stands for:
    /// a key of its own has the row inside, or it passes the row on to a function that needs it.
    fn needs_row(&self, body: &Body, name: &str) -> bool {
        body.expressions
            .iter()
            .any(|(_, expression)| match expression {
                Expr::Call { used, effects, .. } => {
                    self.passes_row_on(used, name) || in_arguments(&effects.row, name)
                }
                Expr::Function(used) => self.passes_row_on(used, name),
                Expr::Apply { effects, .. }
                | Expr::BuiltIn { effects, .. }
                | Expr::Perform { effects, .. } => in_arguments(&effects.row, name),
                Expr::Closure { effects, .. } => in_arguments(effects, name),
                Expr::Handle { handlers, .. } => handlers
                    .iter()
                    .any(|handler| in_arguments(&body.variables[handler.variable].ty, name)),
                Expr::Literal(_)
                | Expr::Variable(_)
                | Expr::Value(_)
                | Expr::Break(_)
                | Expr::Continue(_)
                | Expr::Block { .. }
                | Expr::Match { .. }
                | Expr::Wrap { .. }
                | Expr::Element { .. }
                | Expr::Field { .. }
                | Expr::Text { .. }
                | Expr::Resume(_)
                | Expr::Defer(_)
                | Expr::Try { .. }
                | Expr::Assign { .. }
                | Expr::Return(_)
                | Expr::Panic(_)
                | Expr::Not(_)
                | Expr::Loop { .. }
                | Expr::Negate { .. }
                | Expr::Tuple(_)
                | Expr::Join(_)
                | Expr::Array { .. }
                | Expr::List { .. }
                | Expr::Create { .. }
                | Expr::Arithmetic { .. }
                | Expr::Compare { .. } => false,
            })
    }

    /// Whether a use of a function passes a type with the row variable inside for one of the type
    /// parameters whose text the function needs, or a row with it for one of its row variables
    /// whose text it needs.
    fn passes_row_on(&self, used: &Used, name: &str) -> bool {
        let texts = self.of(used.function).iter();
        let mut texts = texts.filter_map(|position| used.types.get(*position));
        let rows = self.rows_of(used.function).iter();
        let mut rows = rows.filter_map(|position| used.types.get(*position));
        texts.any(|ty| !matches!(ty, Ty::Row(_)) && has_row(ty, name))
            || rows.any(|ty| has_row(ty, name))
    }

    /// Whether the objects of evidence carry the texts of the types that they choose.
    pub(crate) fn is_chosen(&self) -> bool {
        self.is_chosen
    }

    /// Whether making this evidence needs the text of the type parameter with this name: the texts
    /// of the types that an implementation chooses are made from what it got for its parameters.
    pub(crate) fn evidence_needs(&self, evidence: &[Evidence], name: &str) -> bool {
        self.is_chosen
            && evidence.iter().any(|found| match found {
                Evidence::Implementation {
                    types, evidence, ..
                } => {
                    types.iter().any(|ty| mentions(ty, name)) || self.evidence_needs(evidence, name)
                }
                Evidence::Parameter { .. } | Evidence::Own => false,
            })
    }

    /// The positions of the type parameters of a function whose text it gets, in their order.
    pub(crate) fn of(&self, function: ItemId) -> &[usize] {
        self.all.get(&function).map_or(&[], Vec::as_slice)
    }

    /// Whether code needs the text of the type parameter with this name.
    fn needs(&self, body: &Body, name: &str) -> bool {
        body.expressions
            .iter()
            .any(|(_, expression)| match expression {
                Expr::Call { used, effects, .. } => {
                    self.passes_on(used, name)
                        || self.evidence_needs(&used.evidence, name)
                        || mentions(&effects.row, name)
                }
                Expr::Function(used) => {
                    self.passes_on(used, name) || self.evidence_needs(&used.evidence, name)
                }
                Expr::Apply { effects, .. }
                | Expr::BuiltIn { effects, .. }
                | Expr::Perform { effects, .. } => mentions(&effects.row, name),
                // A closure keeps the mark of a row variable of its function (EFF-30).
                Expr::Closure { effects, .. } => {
                    has_row_variable(effects, name) || mentions(effects, name)
                }
                Expr::Handle { handlers, .. } => handlers
                    .iter()
                    .any(|handler| mentions(&body.variables[handler.variable].ty, name)),
                Expr::Literal(_)
                | Expr::Variable(_)
                | Expr::Value(_)
                | Expr::Break(_)
                | Expr::Continue(_)
                | Expr::Block { .. }
                | Expr::Match { .. }
                | Expr::Wrap { .. }
                | Expr::Element { .. }
                | Expr::Field { .. }
                | Expr::Text { .. }
                | Expr::Resume(_)
                | Expr::Defer(_)
                | Expr::Try { .. }
                | Expr::Assign { .. }
                | Expr::Return(_)
                | Expr::Panic(_)
                | Expr::Not(_)
                | Expr::Loop { .. }
                | Expr::Negate { .. }
                | Expr::Tuple(_)
                | Expr::Join(_)
                | Expr::Array { .. }
                | Expr::List { .. }
                | Expr::Create { .. }
                | Expr::Arithmetic { .. }
                | Expr::Compare { .. } => false,
            })
    }

    /// Whether a use of a function passes a type that mentions the parameter for one of the type
    /// parameters whose text the function needs.
    fn passes_on(&self, used: &Used, name: &str) -> bool {
        let mut needed = self.of(used.function).iter();
        needed.any(|position| {
            let ty = used.types.get(*position);
            ty.is_some_and(|ty| mentions(ty, name) || has_row_variable(ty, name))
        })
    }
}

/// Whether a row has the row variable with this name.
fn has_row_variable(row: &Ty, name: &str) -> bool {
    let Ty::Row(effects) = row else {
        return false;
    };
    effects
        .iter()
        .any(|effect| matches!(effect, Ty::Parameter(other) if other == name))
}

/// Whether the row variable with this name is inside the type of an effect of a row, as in
/// `Keep[Job[E]]`, rather than one of the row itself.
fn in_arguments(row: &Ty, name: &str) -> bool {
    let Ty::Row(effects) = row else {
        return false;
    };
    let mut named = effects
        .iter()
        .filter(|effect| !matches!(effect, Ty::Parameter(_)));
    named.any(|effect| effect.parts().any(|part| has_row(part, name)))
}

/// Whether a type has a row with the row variable with this name somewhere inside.
fn has_row(ty: &Ty, name: &str) -> bool {
    has_row_variable(ty, name) || ty.parts().any(|part| has_row(part, name))
}

/// Whether a type mentions the type parameter with this name, other than as a row variable: the
/// handlers of a row variable are found by marks, not by text.
pub(crate) fn mentions(ty: &Ty, name: &str) -> bool {
    if let Ty::Parameter(other) = ty {
        return other == name;
    }
    if let Ty::Row(effects) = ty {
        let mut named = effects
            .iter()
            .filter(|effect| !matches!(effect, Ty::Parameter(_)));
        return named.any(|effect| mentions(effect, name));
    }
    ty.parts().any(|part| mentions(part, name))
}

/// The rows of effects that the code of a function mentions.
fn rows(body: &Body) -> Vec<&Ty> {
    let mut rows = Vec::new();
    for (_, expression) in body.expressions.iter() {
        match expression {
            Expr::Call { effects, .. }
            | Expr::Apply { effects, .. }
            | Expr::BuiltIn { effects, .. }
            | Expr::Perform { effects, .. } => rows.push(&effects.row),
            Expr::Closure { effects, .. } => rows.push(effects),
            Expr::Handle { handlers, .. } => {
                rows.extend(
                    handlers
                        .iter()
                        .map(|handler| &body.variables[handler.variable].ty),
                );
            }
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Value(_)
            | Expr::Function(_)
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Block { .. }
            | Expr::Match { .. }
            | Expr::Wrap { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Text { .. }
            | Expr::Resume(_)
            | Expr::Defer(_)
            | Expr::Try { .. }
            | Expr::Assign { .. }
            | Expr::Return(_)
            | Expr::Panic(_)
            | Expr::Not(_)
            | Expr::Loop { .. }
            | Expr::Negate { .. }
            | Expr::Tuple(_)
            | Expr::Join(_)
            | Expr::Array { .. }
            | Expr::List { .. }
            | Expr::Create { .. }
            | Expr::Arithmetic { .. }
            | Expr::Compare { .. } => {}
        }
    }
    rows
}

/// Whether a type mentions a type that an implementation chooses, such as `C.Item`.
fn has_associated(ty: &Ty) -> bool {
    matches!(ty, Ty::Associated(_)) || ty.parts().any(has_associated)
}
