//! Types as text for the keys of handlers, also when they depend on type parameters (EFF-07).
//!
//! The text of a type that depends on no type parameter is a static object. Otherwise the code
//! joins it from static parts and the texts that the function got for its type parameters. Such a
//! text is a new object, which the local that holds it owns.

use std::slice;

use asterion_abi::RuntimeFunction;
use asterion_core::Ty;

use crate::effects::keys::names::KeyNames;
use crate::evidence::builder::Builder;
use crate::problem::{Feature, Lowered, Problem};
use crate::statics;
use crate::types::TypeScope;
use asterion_mir::Value;
use asterion_mir::{Class, LocalId};

/// A part of the text of a type.
enum Part {
    /// Text that is known before the program runs.
    Known(String),
    /// The text of what a type parameter or a chosen type (`C.Item`) stands for, by the name
    /// that the code writes.
    Parameter(String),
    /// The text of the row that a row variable stands for, by its name.
    Row(String),
}

/// A local with the text of a type, the same as `Ty::to_string` gives once the type parameters are
/// put in. `scope` has the local with the text of each type parameter that the code got.
pub(crate) fn text_of<'core>(
    builder: &mut impl Builder<'core>,
    ty: &Ty,
    scope: &TypeScope,
) -> Lowered<LocalId> {
    let mut parts = Vec::new();
    write(&builder.context().key_names, ty, &mut parts)?;
    let mut text: Option<LocalId> = None;
    let mut waiting: Option<LocalId> = None;
    for part in parts {
        let next = match part {
            Part::Known(known) => {
                let known = builder.context().text(&known)?;
                builder.let_local("text", Class::Number, Value::Static(known))?
            }
            Part::Parameter(name) => {
                let found = scope.texts.iter().find(|text| text.name == name);
                let found = found.ok_or(Problem::NotYet(Feature::EffectOfTypeParameter))?;
                found.local
            }
            Part::Row(name) => {
                let found = scope.rows.iter().find(|text| text.name == name);
                let found = found.ok_or(Problem::NotYet(Feature::EffectOfTypeParameter))?;
                found.local
            }
        };
        // Three at a time where it can, as `Fail[` with the text of `E` and `]`.
        text = match (text, waiting.take()) {
            (None, _) => Some(next),
            (Some(left), None) => {
                waiting = Some(next);
                Some(left)
            }
            (Some(left), Some(middle)) => {
                let parts = vec![left, middle, next];
                let joined = Value::Runtime(RuntimeFunction::TextJoinThree, parts);
                Some(builder.let_local("text", Class::Object, joined)?)
            }
        };
    }
    match (text, waiting) {
        (Some(left), Some(last)) => {
            let joined = Value::Runtime(RuntimeFunction::TextJoin, vec![left, last]);
            builder.let_local("text", Class::Object, joined)
        }
        (Some(text), None) => Ok(text),
        (None, _) => Err(Problem::Broken("a type without text")),
    }
}

/// Adds the parts of the text of a type, joining text that is known.
fn write(names: &KeyNames, ty: &Ty, parts: &mut Vec<Part>) -> Lowered<()> {
    if !statics::has_parameter(ty) {
        known(&names.text(ty), parts);
        return Ok(());
    }
    let (start, inner, end) = match ty {
        Ty::Parameter(name) => {
            parts.push(Part::Parameter(name.clone()));
            return Ok(());
        }
        Ty::Named {
            id,
            name,
            arguments,
        }
        | Ty::Effect {
            id,
            name,
            arguments,
        } => (format!("{}[", names.of(*id, name)), &arguments[..], "]"),
        Ty::Array(element) => ("Array[".to_owned(), slice::from_ref(&**element), "]"),
        Ty::Tuple(elements) => ("(".to_owned(), &elements[..], ")"),
        Ty::Associated(_) => {
            parts.push(Part::Parameter(ty.to_string()));
            return Ok(());
        }
        Ty::Row(effects) => {
            let [Ty::Parameter(name)] = &effects[..] else {
                return Err(Problem::NotYet(Feature::EffectOfTypeParameter));
            };
            parts.push(Part::Row(name.clone()));
            return Ok(());
        }
        Ty::Function { .. } => return Err(Problem::NotYet(Feature::EffectOfTypeParameter)),
        Ty::Integer(_) | Ty::Float(_) | Ty::Char | Ty::Bool | Ty::String | Ty::Unit | Ty::Never => {
            return Err(Problem::Broken("a type parameter in a simple type"));
        }
    };
    known(&start, parts);
    for (position, argument) in inner.iter().enumerate() {
        if position > 0 {
            known(", ", parts);
        }
        write(names, argument, parts)?;
    }
    known(end, parts);
    Ok(())
}

/// Adds text that is known to the parts.
fn known(text: &str, parts: &mut Vec<Part>) {
    if let Some(Part::Known(last)) = parts.last_mut() {
        last.push_str(text);
    } else {
        parts.push(Part::Known(text.to_owned()));
    }
}
