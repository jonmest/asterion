//! `local` and `kept` before the type of a parameter (MODE-36, MODE-41).

use asterion_resolve::{
    Located, Mode, Primitive, Signature, SignatureKind, TypeDefinition, TypeId, TypeRef,
};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker;
use crate::context::Context;
use crate::traits::functions;
use crate::types::limits::ALIAS_DEPTH;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::written::{FunctionTypes, Source, Written};

/// Whether `ty` is copied when it is passed or stored, so `local` says nothing about it (MODE-05).
pub(crate) fn is_copied(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Primitive(
            Primitive::I8
                | Primitive::I16
                | Primitive::I32
                | Primitive::I64
                | Primitive::U8
                | Primitive::U16
                | Primitive::U32
                | Primitive::U64
                | Primitive::Usize
                | Primitive::F32
                | Primitive::F64
                | Primitive::Bool
                | Primitive::Char
                | Primitive::Unit
        )
    )
}

/// For each parameter of a function of an implementation, whether it is `local` because the
/// implementation writes no mode for it and the trait does not keep the argument (MODE-17). Empty
/// for other functions.
pub(crate) fn from_trait(item: ItemId, signature: &Signature, context: &Context<'_>) -> Vec<bool> {
    let SignatureKind::Function(own) = &signature.kind else {
        return Vec::new();
    };
    let Some(wanted_item) = functions::trait_function(item, signature, context) else {
        return Vec::new();
    };
    let Some(wanted) = (context.signatures)(wanted_item) else {
        return Vec::new();
    };
    let SignatureKind::Function(function) = &wanted.kind else {
        return Vec::new();
    };
    let mut types = Types::default();
    let arguments = checker::own_parameters(wanted_item, wanted, context, &mut types);
    let source = Source::new(wanted, &arguments);
    let ids: Vec<_> = function
        .parameters
        .iter()
        .map(|parameter| parameter.ty)
        .collect();
    let local = Written::silent(*context, wanted_item, &mut types, |written| {
        written.parameters(&ids, source).local
    });
    let written = own
        .parameters
        .iter()
        .map(|parameter| &signature.types[parameter.ty]);
    let has_mode = written.map(|written| matches!(written.content, TypeRef::WithModes(..)));
    let pairs = has_mode.zip(local);
    pairs.map(|(has_mode, local)| local && !has_mode).collect()
}

/// Makes the parameters `local` that are `local` because of the trait (`from_trait`), unless
/// their type is copied, so that `local` says nothing about it (MODE-05).
pub(crate) fn with_trait(
    local: &mut [bool],
    from_trait: &[bool],
    parameters: &[TyId],
    types: &Types,
) {
    let all = local.iter_mut().zip(from_trait).zip(parameters);
    for ((local, from_trait), ty) in all {
        if *from_trait && !is_copied(types.get(*ty)) {
            *local = true;
        }
    }
}

/// For each parameter of a function of an implementation, whether it keeps an argument that the
/// trait does not keep (MODE-17). `from_trait` says which ones have the mode of the trait.
pub(crate) fn keeps_more(
    from_trait: &[bool],
    found: &FunctionTypes,
    wanted: &[bool],
    types: &Types,
) -> Vec<bool> {
    let mut keeps_nothing = found.local.to_vec();
    with_trait(&mut keeps_nothing, from_trait, &found.parameters, types);
    let all = keeps_nothing.iter().zip(wanted).zip(&found.parameters);
    let keeps_more = all.map(|((keeps_nothing, wanted), ty)| {
        *wanted && !*keeps_nothing && !is_copied(types.get(*ty))
    });
    keeps_more.collect()
}

/// The type of a parameter.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Parameter {
    pub(crate) ty: TyId,
    /// Whether the function does not keep the argument.
    pub(crate) is_local: bool,
}

/// The types of the parameters of a function.
pub(super) struct Parameters {
    pub(super) types: Box<[TyId]>,
    /// For each one, whether the function does not keep the argument.
    pub(super) local: Box<[bool]>,
}

impl Written<'_, '_> {
    /// The type of a parameter. A function that is passed is `local` without the word (MODE-41).
    pub(crate) fn parameter(&mut self, id: TypeId, source: Source<'_>) -> Parameter {
        let Located { content, node } = &source.written[id];
        let TypeRef::WithModes(modes, inner) = content else {
            let ty = self.ty(id, source);
            let is_local = self.is_function(id, source);
            return Parameter { ty, is_local };
        };
        let ty = self.ty(*inner, source);
        let is_function = self.is_function(*inner, source);
        let is_known = !matches!(self.types.get(ty), Ty::Error(_));
        let is_copied = is_copied(self.types.get(ty));
        let problem = match **modes {
            [Mode::Local] if is_function => Some(
                "a function that is passed is `local` already, so the word is not written here",
            ),
            [Mode::Kept] if !is_function && is_known => {
                Some("`kept` is written only before the type of a function")
            }
            [Mode::Local | Mode::Kept] => None,
            _ => return self.other_modes(modes, *node),
        };
        if let Some(problem) = problem {
            self.error(SpecRule::MODE_41, *node, problem.to_owned());
        }
        let is_local = matches!(**modes, [Mode::Local]) && !is_copied;
        Parameter { ty, is_local }
    }

    /// The types of several parameters, and which of them are `local`.
    pub(super) fn parameters(&mut self, ids: &[TypeId], source: Source<'_>) -> Parameters {
        let parameters: Vec<_> = ids.iter().map(|id| self.parameter(*id, source)).collect();
        Parameters {
            types: parameters.iter().map(|parameter| parameter.ty).collect(),
            local: parameters
                .iter()
                .map(|parameter| parameter.is_local)
                .collect(),
        }
    }

    /// Whether a written type is the type of a function: a function type, or a name for one. A
    /// type parameter is not, whatever it stands for, also not behind a name as in `type Id[T] = T`.
    /// Otherwise the code that has the type parameter and the code that knows the type would not
    /// agree on whether the parameter is `local`.
    fn is_function(&self, id: TypeId, source: Source<'_>) -> bool {
        let mut written = source.written;
        let mut id = id;
        for _ in 0..ALIAS_DEPTH {
            let TypeRef::Named(item, _) = &written[id].content else {
                return matches!(written[id].content, TypeRef::Function(_));
            };
            let Some(declared) = self.context.declared(*item) else {
                return false;
            };
            let TypeDefinition::Alias(target) = declared.definition else {
                return false;
            };
            written = &declared.signature.types;
            id = *target;
        }
        false
    }

    /// `local` or `kept` in a place that is not the type of a parameter.
    pub(super) fn misplaced_mode(&mut self, modes: &[Mode], node: NodeId) -> TyId {
        let message = match modes {
            [Mode::Local] => "`local` is written only before the type of a parameter",
            [Mode::Kept] => "`kept` is written only before the function type of a parameter",
            _ => return self.other_modes(modes, node).ty,
        };
        let rule = if modes == [Mode::Local] {
            SpecRule::MODE_36
        } else {
            SpecRule::MODE_41
        };
        let error = self.error(rule, node, message.to_owned());
        self.types.error(error)
    }

    fn other_modes(&mut self, modes: &[Mode], node: NodeId) -> Parameter {
        let ty = if modes.contains(&Mode::Unique) {
            self.unsupported(SpecRule::MODE_01, node, "`unique` is")
        } else if modes.contains(&Mode::Once) {
            self.unsupported(SpecRule::MODE_01, node, "`once` is")
        } else {
            let message = "only one of `local` and `kept` can be written before a type";
            let error = self.error(SpecRule::MODE_36, node, message.to_owned());
            self.types.error(error)
        };
        Parameter {
            ty,
            is_local: false,
        }
    }
}
