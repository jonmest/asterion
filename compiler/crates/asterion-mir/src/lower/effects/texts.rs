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

use asterion_core::{Body, Expr, Program, Ty, Used};
use asterion_span::{ItemId, UnorderedMap};

/// The positions of the type parameters whose text each function gets.
#[derive(Debug, Default)]
pub(crate) struct Texts {
    all: UnorderedMap<ItemId, Vec<usize>>,
}

impl Texts {
    /// What every function of a program needs. A function of a trait needs the text of one of
    /// its own type parameters if a function of an implementation of it does, because a call
    /// through the trait does not know which implementation it reaches.
    pub(crate) fn new(core: &Program) -> Self {
        let mut texts = Texts::default();
        let mut is_changed = true;
        while is_changed {
            is_changed = false;
            for function in &core.functions {
                let names = function.type_parameters.iter().enumerate();
                let needed = names.filter(|(_, name)| texts.needs(&function.body, name));
                let needed: Vec<usize> = needed.map(|(position, _)| position).collect();
                is_changed |= texts.add(function.id, &needed);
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
                    self.passes_on(used, name) || mentions(&effects.row, name)
                }
                Expr::Function(used) => self.passes_on(used, name),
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

/// Whether a type mentions the type parameter with this name, other than as a row variable: the
/// handlers of a row variable are found by marks, not by text.
fn mentions(ty: &Ty, name: &str) -> bool {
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
