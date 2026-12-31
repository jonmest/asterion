//! How a declared function takes closures with any effects and passes the effects on, as text for a
//! message (EFF-08).

use asterion_resolve::{ParamId, Signature, SignatureKind};
use asterion_span::ItemId;

use crate::checker;
use crate::checker::Checker;
use crate::context::Context;
use crate::traits::functions;
use crate::types::display::Writer;
use crate::types::ty::{Function, Ty, Types};
use crate::types::written;
use crate::types::written::{Source, Written};

/// The names that a new type parameter for effects can have.
const NAMES: [&str; 3] = ["E", "F", "G"];

/// The type parameter that stands for the effects of the closure.
struct ForEffects {
    name: String,
    /// The type parameters as the function would have them.
    brackets: String,
}

impl Checker<'_, '_> {
    /// `fn twice[E](count: fn(i32) -> i32 does E) -> i32 does E`: the function `callee` with a parameter
    /// at `position` that takes functions with any effects.
    pub(super) fn with_effects_of_parameter(
        &self,
        callee: ItemId,
        position: usize,
    ) -> Option<String> {
        let signature = (self.context.signatures)(callee)?;
        let SignatureKind::Function(function) = &signature.kind else {
            return None;
        };
        let mut types = Types::default();
        let own = checker::own_parameters(callee, signature, &self.context, &mut types);
        let written = Written::silent(self.context, callee, &mut types, |all| {
            written::function_types(all, function, Source::new(signature, &own))
        });
        let Ty::Function(taken) = types.get(*written.parameters.get(position)?).clone() else {
            return None;
        };
        let taken_row = taken.row;
        let row = types.pure();
        let taken = types.add(Ty::Function(Function { row, ..taken }));
        let ForEffects { name, brackets } = for_effects(callee, signature, &self.context)?;
        let writer = Writer {
            context: self.context,
            generics: &signature.generics,
            types: &types,
        };
        let with_more = |row| {
            let mut effects = writer.effects(row);
            if !effects.contains(&name) {
                effects.push(name.clone());
            }
            effects
        };
        let inside = match &with_more(taken_row)[..] {
            [only] => only.clone(),
            several => format!("({})", several.join(", ")),
        };
        let before = if position > 0 { ".., " } else { "" };
        let is_last = position + 1 == function.parameters.len();
        let after = if is_last { "" } else { ", .." };
        Some(format!(
            "fn {}{brackets}({before}{}: {} does {inside}{after}) -> {} does {}",
            // A function of a trait has the name of the trait before its own.
            self.text(callee.name)
                .rsplit('.')
                .next()
                .unwrap_or_default(),
            self.text(function.parameters.get(position)?.name),
            writer.text(taken),
            writer.text(written.result),
            with_more(written.row).join(", ")
        ))
    }
}

/// The type parameter for effects that a function has, or a new one.
fn for_effects(callee: ItemId, signature: &Signature, context: &Context<'_>) -> Option<ForEffects> {
    let generics = &signature.generics;
    let mut known = generics.iter().enumerate();
    let known = known.find(|(position, _)| {
        functions::is_row(callee, signature, ParamId::new(*position), context)
    });
    if let Some((_, generic)) = known {
        let name = context.text(generic.name);
        let brackets = "[..]".to_owned();
        return Some(ForEffects { name, brackets });
    }
    let is_free = |name: &&str| {
        let mut generics = generics.iter();
        generics.all(|generic| context.text(generic.name) != **name)
    };
    let name = NAMES.into_iter().find(is_free)?.to_owned();
    let brackets = if generics.is_empty() {
        format!("[{name}]")
    } else {
        format!("[.., {name}]")
    };
    Some(ForEffects { name, brackets })
}
