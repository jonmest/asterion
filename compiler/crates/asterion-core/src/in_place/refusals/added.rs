//! What the elements are of an array that a change only adds some to (EXP-07).
//!
//! In a native program, such an array shares the other elements with the old one, unless something in them can be closed
//! as soon as nobody has it any more.

use crate::built_in::BuiltIn;
use crate::in_place::variables::Code;
use crate::tree::{Expr, ExprId};
use crate::ty::{Definition, Ty, TypeDeclaration};

/// What the elements are of an array that changes only add some to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::in_place) enum Added {
    /// They have this type.
    Known(Ty),
    /// The code does not say their type where it is looked for.
    Unknown,
}

/// What the elements are if all of these calls only add some to an array: with `push` or `concat`, or in a function of
/// the program that does nothing else with it. `None` if one does more.
pub(super) fn by(
    code: &Code<'_>,
    types: &[TypeDeclaration],
    calls: impl Iterator<Item = ExprId>,
) -> Option<Added> {
    let elements: Option<Vec<Added>> = calls.map(|call| by_one(code, types, call)).collect();
    elements?.pop()
}

fn by_one(code: &Code<'_>, types: &[TypeDeclaration], call: ExprId) -> Option<Added> {
    let library = code.library;
    if let Some((copied, _)) = library.copying(code.body, call)
        && let Expr::Call { used, .. } = &code.body.expressions[call]
    {
        let growing = library.growing.get(&copied.function)?;
        let names = &growing.type_parameters;
        return Some(match &growing.element {
            Added::Known(element) => Added::Known(element.with_types(names, &used.types)),
            Added::Unknown => Added::Unknown,
        });
    }
    let changing = library.changing(code.body, call)?;
    let is_adding = matches!(
        changing.owned,
        BuiltIn::ArrayPushOwned | BuiltIn::ArrayConcatOwned
    );
    is_adding.then(|| {
        if let Some(Ty::Array(element)) = type_of(code, types, changing.array) {
            Added::Known(*element)
        } else {
            Added::Unknown
        }
    })
}

/// The type of an array that is changed, or of something around it: a variable, a part of one, or another change.
fn type_of(code: &Code<'_>, types: &[TypeDeclaration], expr: ExprId) -> Option<Ty> {
    let body = code.body;
    let current = &body.expressions[expr];
    if let Expr::Variable(variable) = current {
        return Some(body.variables[*variable].ty.clone());
    }
    if let Expr::Element { value, position } = current {
        let Ty::Tuple(parts) = type_of(code, types, *value)? else {
            return None;
        };
        return parts.get(*position).cloned();
    }
    if let Expr::Field { value, name } = current {
        let Ty::Named { id, arguments, .. } = type_of(code, types, *value)? else {
            return None;
        };
        let declaration = types.iter().find(|declaration| declaration.id == id)?;
        let Definition::Record(fields) = &declaration.definition else {
            return None;
        };
        let field = fields.iter().find(|field| field.name == *name)?;
        return Some(
            field
                .ty
                .with_types(&declaration.type_parameters, &arguments),
        );
    }
    if let Expr::BuiltIn {
        function: BuiltIn::ArrayElement,
        arguments,
        ..
    } = current
    {
        let Ty::Array(element) = type_of(code, types, *arguments.first()?)? else {
            return None;
        };
        return Some(*element);
    }
    type_of(code, types, code.library.changing(body, expr)?.array)
}
