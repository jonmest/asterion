//! What each `with` handles, at the end of its line: the effects that the code below it has because of the
//! call, and that the call does not need itself.

use asterion_check::{Checked, Function, Ty, TyId, type_text};
use asterion_resolve::{
    Body, ClosureForm, EffectRef, Expr, ExprId, FunctionSignature, Primitive, Row, Signature,
    SignatureKind, TypeId, TypeRef,
};
use asterion_span::Anchor;

use crate::project::editor::{Inlay, InlayKind};
use crate::project::index::Declared;

/// The hints for each `with` of a declaration that handles something.
// [PKG-24]
pub(super) fn hints(declared: &Declared<'_>, checked: &Checked, body: &Body) -> Vec<Inlay> {
    let calls = body.expressions.iter().filter_map(|(id, expression)| {
        // The function of a method call is known by the call itself.
        let (function, arguments) = if let Expr::Call {
            function,
            arguments,
        } = &expression.content
        {
            (*function, arguments)
        } else if let Expr::MethodCall { arguments, .. } = &expression.content {
            (id, arguments)
        } else {
            return None;
        };
        let block = arguments.last()?.value;
        let is_rest = matches!(&body.expressions[block].content, Expr::Closure(closure)
            if closure.form == ClosureForm::With);
        is_rest.then_some((function, block))
    });
    let hints = calls.filter_map(|(function, block)| {
        let handled = handled(declared, checked, function, block)?;
        let names = handled.into_iter().map(|effect| {
            let generics = &declared.signature.generics;
            type_text(declared.context, generics, &checked.types, effect)
        });
        let mut names: Vec<_> = names.collect();
        names.sort();
        // The place of the block is that of the `with`.
        let anchor = Anchor {
            item: declared.item,
            node: body.expressions[block].node,
        };
        let range = declared.file.parsed.find(anchor)?;
        (!names.is_empty()).then(|| Inlay {
            offset: range.end(),
            label: format!("handles {}", names.join(", ")),
            kind: InlayKind::Handled,
        })
    });
    hints.collect()
}

/// The effects that `function` handles in its last argument, which is `block`.
fn handled(
    declared: &Declared<'_>,
    checked: &Checked,
    function: ExprId,
    block: ExprId,
) -> Option<Vec<TyId>> {
    let type_of = |id: ExprId| checked.expressions.get(&id).copied();
    let block = function_type(checked, type_of(block)?)?;
    let given = effects(checked, block.row).filter(|effect| can_happen(checked, *effect));
    let Some(used) = checked.functions.get(&function) else {
        // A function in a variable has only the type that it has here.
        let called = function_type(checked, type_of(function)?)?;
        let own: Vec<_> = effects(checked, called.row).collect();
        return Some(given.filter(|effect| !own.contains(effect)).collect());
    };
    let signature = (declared.context.signatures)(used.item)?;
    let written = Written {
        signature,
        arguments: &used.arguments,
        checked,
    };
    let SignatureKind::Function(called) = &signature.kind else {
        return None;
    };
    let wanted = written.row_of_last(called)?;
    let is_handled =
        |effect: &TyId| written.has(wanted, *effect) && !written.has(&called.effects, *effect);
    Some(given.filter(is_handled).collect())
}

fn function_type(checked: &Checked, ty: TyId) -> Option<&Function> {
    if let Ty::Function(function) = checked.types.get(ty) {
        Some(function)
    } else {
        None
    }
}

/// The effects of a row, without the type parameters that stand for others.
fn effects(checked: &Checked, row: TyId) -> impl Iterator<Item = TyId> {
    let parts = checked.types.get(row).parts();
    parts.filter(|part| matches!(checked.types.get(*part), Ty::Effect(..)))
}

/// Whether an effect can happen: `Fail[Never]` is what a function has room for that catches several failures, if
/// there are fewer.
fn can_happen(checked: &Checked, effect: TyId) -> bool {
    let is_never = |part| matches!(checked.types.get(part), Ty::Primitive(Primitive::Never));
    !checked.types.get(effect).parts().any(is_never)
}

/// The declaration of a function, and what its type parameters stand for in a call.
struct Written<'checked> {
    signature: &'checked Signature,
    arguments: &'checked [TyId],
    checked: &'checked Checked,
}

impl<'checked> Written<'checked> {
    /// The effects that the last parameter can have, which is a function.
    fn row_of_last(&self, function: &'checked FunctionSignature) -> Option<&'checked Row> {
        if let TypeRef::Function(last) = self.content(function.parameters.last()?.ty) {
            Some(&last.effects)
        } else {
            None
        }
    }

    /// A type without the words before it.
    fn content(&self, ty: TypeId) -> &'checked TypeRef {
        let mut content = &self.signature.types[ty].content;
        while let TypeRef::WithModes(_, inner) | TypeRef::Own(inner) = content {
            content = &self.signature.types[*inner].content;
        }
        content
    }

    /// Whether a row names an effect itself, and not only by a type parameter for further effects.
    fn has(&self, row: &Row, effect: TyId) -> bool {
        row.effects.iter().any(|written| self.is(written, effect))
    }

    fn is(&self, written: &EffectRef, effect: TyId) -> bool {
        let Ty::Effect(item, arguments) = self.checked.types.get(effect) else {
            return false;
        };
        let mut arguments = written.arguments.iter().zip(arguments);
        *item == written.effect && arguments.all(|(written, found)| self.fits(*written, *found))
    }

    /// Whether a type argument can be the one that is written, by the first word of both.
    fn fits(&self, written: TypeId, found: TyId) -> bool {
        let ty = self.checked.types.get(found);
        match self.content(written) {
            TypeRef::Param(parameter) => {
                self.arguments.get(parameter.position()).copied() == Some(found)
            }
            TypeRef::Named(item, _) => matches!(ty, Ty::Named(found, _) if found == item),
            TypeRef::Primitive(primitive) => {
                matches!(ty, Ty::Primitive(found) if found == primitive)
            }
            TypeRef::Error(_)
            | TypeRef::Array(_)
            | TypeRef::Associated(..)
            | TypeRef::Own(_)
            | TypeRef::Chosen(..)
            | TypeRef::Tuple(_)
            | TypeRef::Function(_)
            | TypeRef::WithModes(..)
            | TypeRef::Row(_) => true,
        }
    }
}
