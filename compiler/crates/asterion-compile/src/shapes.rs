//! Questions about the types in a signature: which type parameters they mention, and whether
//! other packages can name them.

use asterion_resolve::{
    EffectRef, FunctionType, Located, ParamId, Row, Signature, SignatureKind, TypeDefinition,
    TypeId, TypeRef,
};
use asterion_span::{ItemId, NodeId};

/// The type that an alias stands for, with the signature that its types belong to.
pub(crate) struct Alias {
    pub(crate) signature: Signature,
    pub(crate) target: TypeId,
}

/// The alias that `item` declares, if it is a type alias.
pub(crate) fn alias_of<'program>(
    signatures: &'program dyn Fn(ItemId) -> Option<&'program Signature>,
    item: ItemId,
) -> Option<Alias> {
    let signature = signatures(item)?;
    let SignatureKind::Type(TypeDefinition::Alias(target), _) = &signature.kind else {
        return None;
    };
    Some(Alias {
        signature: signature.clone(),
        target: *target,
    })
}

/// The type parameters of an implementation in the order in which they first appear in `target`,
/// followed by those that do not appear there.
pub(crate) fn parameter_order(
    signature: &Signature,
    target: TypeId,
    name_of: &dyn Fn(ItemId) -> String,
) -> Vec<ParamId> {
    let mut order = Vec::new();
    collect_type_parameters(signature, target, name_of, &mut order);
    for position in 0..signature.generics.len() {
        remember_parameter(ParamId::new(position), &mut order);
    }
    order
}

/// Adds the type parameters in `ty` to `order` when they are not there yet.
fn collect_type_parameters(
    signature: &Signature,
    ty: TypeId,
    name_of: &dyn Fn(ItemId) -> String,
    order: &mut Vec<ParamId>,
) {
    match &signature.types[ty].content {
        TypeRef::Error(_) | TypeRef::Primitive(_) => {}
        TypeRef::Named(_, arguments) => {
            for argument in arguments {
                collect_type_parameters(signature, *argument, name_of, order);
            }
        }
        TypeRef::Array(element) | TypeRef::Own(element) => {
            collect_type_parameters(signature, *element, name_of, order);
        }
        TypeRef::Param(parameter) | TypeRef::Associated(parameter, _) => {
            remember_parameter(*parameter, order);
        }
        TypeRef::Chosen(own, _, _) => collect_type_parameters(signature, *own, name_of, order),
        TypeRef::Tuple(parts) => {
            for part in parts {
                collect_type_parameters(signature, *part, name_of, order);
            }
        }
        TypeRef::WithModes(_, inner) => {
            collect_type_parameters(signature, *inner, name_of, order);
        }
        TypeRef::Function(function) => {
            for parameter in &function.parameters {
                collect_type_parameters(signature, *parameter, name_of, order);
            }
            collect_type_parameters(signature, function.result, name_of, order);
            collect_row_parameters(signature, &function.effects, name_of, order);
        }
        TypeRef::Row(row) => collect_row_parameters(signature, row, name_of, order),
    }
}

fn collect_row_parameters(
    signature: &Signature,
    row: &Row,
    name_of: &dyn Fn(ItemId) -> String,
    order: &mut Vec<ParamId>,
) {
    let mut effects: Vec<_> = row.effects.iter().collect();
    // The same effect can be there twice, with other arguments.
    let key = |effect: &&EffectRef| {
        let arguments = effect.arguments.iter();
        let arguments: Vec<_> = arguments
            .map(|ty| written(signature, *ty, name_of))
            .collect();
        format!("{}[{}]", name_of(effect.effect), arguments.join(", "))
    };
    effects.sort_by_cached_key(key);
    for effect in effects {
        for argument in &effect.arguments {
            collect_type_parameters(signature, *argument, name_of, order);
        }
    }
    if let Some(variable) = row.variable {
        remember_parameter(variable, order);
    }
}

/// A type as text that does not depend on the names or the order of the type parameters: each
/// one is written as the traits that it needs.
fn written(signature: &Signature, ty: TypeId, name_of: &dyn Fn(ItemId) -> String) -> String {
    let all = |types: &[TypeId]| {
        let types = types.iter().map(|ty| written(signature, *ty, name_of));
        types.collect::<Vec<_>>().join(", ")
    };
    match &signature.types[ty].content {
        TypeRef::Error(_) => String::new(),
        TypeRef::Primitive(primitive) => format!("{primitive:?}"),
        TypeRef::Named(item, arguments) => format!("{}[{}]", name_of(*item), all(arguments)),
        TypeRef::Array(inner)
        | TypeRef::Own(inner)
        | TypeRef::Chosen(inner, _, _)
        | TypeRef::WithModes(_, inner) => format!("[{}]", written(signature, *inner, name_of)),
        TypeRef::Param(parameter) | TypeRef::Associated(parameter, _) => {
            let generic = signature.generics.get(parameter.position());
            let bounds = generic.into_iter().flat_map(|generic| &generic.bounds);
            let mut bounds: Vec<_> = bounds
                .filter_map(|bound| bound.of.ok())
                .map(name_of)
                .collect();
            bounds.sort();
            format!("_: {}", bounds.join(" + "))
        }
        TypeRef::Tuple(parts) => format!("({})", all(parts)),
        TypeRef::Function(function) => {
            let result = written(signature, function.result, name_of);
            let effects = row_names(&function.effects, name_of);
            format!(
                "fn({}) -> {result} does {effects}",
                all(&function.parameters)
            )
        }
        TypeRef::Row(row) => row_names(row, name_of),
    }
}

/// The names of the effects of a row, sorted.
fn row_names(row: &Row, name_of: &dyn Fn(ItemId) -> String) -> String {
    let mut names: Vec<_> = row
        .effects
        .iter()
        .map(|effect| name_of(effect.effect))
        .collect();
    names.sort();
    names.join(", ")
}

fn remember_parameter(parameter: ParamId, order: &mut Vec<ParamId>) {
    if !order.contains(&parameter) {
        order.push(parameter);
    }
}

/// Whether other packages can name the type, because every named type and effect inside it is
/// public.
pub(crate) fn nameable_type(
    signature: &Signature,
    ty: TypeId,
    is_public: &dyn Fn(ItemId) -> bool,
    alias_of: &dyn Fn(ItemId) -> Option<Alias>,
) -> bool {
    nameable_type_in(signature, ty, is_public, alias_of, &mut Vec::new())
}

fn nameable_type_in(
    signature: &Signature,
    ty: TypeId,
    is_public: &dyn Fn(ItemId) -> bool,
    alias_of: &dyn Fn(ItemId) -> Option<Alias>,
    seen: &mut Vec<ItemId>,
) -> bool {
    match &signature.types[ty].content {
        TypeRef::Error(_) => false,
        TypeRef::Primitive(_) | TypeRef::Param(_) | TypeRef::Associated(..) => true,
        TypeRef::Array(element) | TypeRef::Own(element) | TypeRef::WithModes(_, element) => {
            nameable_type_in(signature, *element, is_public, alias_of, seen)
        }
        TypeRef::Named(item, arguments) => {
            let arguments_public = arguments
                .iter()
                .all(|argument| nameable_type_in(signature, *argument, is_public, alias_of, seen));
            if !arguments_public {
                return false;
            }
            if is_public(*item) {
                return true;
            }
            if seen.contains(item) {
                return false;
            }
            let Some(alias) = alias_of(*item) else {
                return false;
            };
            seen.push(*item);
            let nameable =
                nameable_type_in(&alias.signature, alias.target, is_public, alias_of, seen);
            seen.pop();
            nameable
        }
        TypeRef::Chosen(own, _, _) => nameable_type_in(signature, *own, is_public, alias_of, seen),
        TypeRef::Tuple(parts) => parts
            .iter()
            .all(|part| nameable_type_in(signature, *part, is_public, alias_of, seen)),
        TypeRef::Function(function) => {
            let parameters = &function.parameters;
            parameters
                .iter()
                .all(|parameter| nameable_type_in(signature, *parameter, is_public, alias_of, seen))
                && nameable_type_in(signature, function.result, is_public, alias_of, seen)
                && nameable_row(signature, &function.effects, is_public, alias_of, seen)
        }
        TypeRef::Row(row) => nameable_row(signature, row, is_public, alias_of, seen),
    }
}

fn nameable_row(
    signature: &Signature,
    row: &Row,
    is_public: &dyn Fn(ItemId) -> bool,
    alias_of: &dyn Fn(ItemId) -> Option<Alias>,
    seen: &mut Vec<ItemId>,
) -> bool {
    row.effects.iter().all(|effect| {
        is_public(effect.effect)
            && effect
                .arguments
                .iter()
                .all(|argument| nameable_type_in(signature, *argument, is_public, alias_of, seen))
    })
}

/// Which aliases are replaced.
pub(crate) struct Hidden<'view> {
    /// Whether other packages cannot name the declaration.
    pub(crate) is_hidden: &'view dyn Fn(ItemId) -> bool,
    pub(crate) alias_of: &'view dyn Fn(ItemId) -> Option<Alias>,
}

/// The type `ty` of `signature` without hidden aliases. Its parts are added to `signature`.
pub(crate) fn expand(signature: &mut Signature, ty: TypeId, hidden: &Hidden<'_>) -> TypeId {
    expand_in(signature, ty, hidden, &mut Vec::new())
}

fn expand_in(
    signature: &mut Signature,
    ty: TypeId,
    hidden: &Hidden<'_>,
    inside: &mut Vec<ItemId>,
) -> TypeId {
    let Located { content, node } = signature.types[ty].clone();
    let mut expand = |ty: TypeId| expand_in(signature, ty, hidden, inside);
    let content = match content {
        TypeRef::Error(_) | TypeRef::Primitive(_) | TypeRef::Param(_) | TypeRef::Associated(..) => {
            return ty;
        }
        TypeRef::Named(item, arguments) => {
            let arguments: Box<[TypeId]> = arguments.iter().map(|ty| expand(*ty)).collect();
            let named = Named {
                item,
                arguments: &arguments,
                node,
            };
            if let Some(target) = target_of(signature, &named, hidden, inside) {
                return target;
            }
            TypeRef::Named(item, arguments)
        }
        TypeRef::Array(element) => TypeRef::Array(expand(element)),
        TypeRef::Own(own) => TypeRef::Own(expand(own)),
        TypeRef::Chosen(own, item, name) => TypeRef::Chosen(expand(own), item, name),
        TypeRef::WithModes(modes, inner) => TypeRef::WithModes(modes, expand(inner)),
        TypeRef::Tuple(parts) => TypeRef::Tuple(parts.iter().map(|ty| expand(*ty)).collect()),
        TypeRef::Function(function) => TypeRef::Function(Box::new(FunctionType {
            parameters: function.parameters.iter().map(|ty| expand(*ty)).collect(),
            result: expand(function.result),
            effects: with_arguments(&function.effects, &mut expand),
        })),
        TypeRef::Row(row) => TypeRef::Row(with_arguments(&row, &mut expand)),
    };
    signature.types.alloc(Located { content, node })
}

/// A row whose type arguments went through `change`.
fn with_arguments(row: &Row, change: &mut dyn FnMut(TypeId) -> TypeId) -> Row {
    let effects = row.effects.iter().map(|effect| EffectRef {
        effect: effect.effect,
        arguments: effect.arguments.iter().map(|ty| change(*ty)).collect(),
        node: effect.node,
    });
    Row {
        effects: effects.collect(),
        variable: row.variable,
        error: row.error,
    }
}

/// A named type with its arguments, which are in the signature that is changed.
struct Named<'types> {
    item: ItemId,
    arguments: &'types [TypeId],
    node: NodeId,
}

/// What a hidden alias stands for with these arguments. `None` if `named` is no such alias, or
/// if it cannot be written without it.
fn target_of(
    signature: &mut Signature,
    named: &Named<'_>,
    hidden: &Hidden<'_>,
    inside: &mut Vec<ItemId>,
) -> Option<TypeId> {
    let item = named.item;
    if !(hidden.is_hidden)(item) || inside.contains(&item) {
        return None;
    }
    let alias = (hidden.alias_of)(item)?;
    let copied = copy(signature, &alias.signature, alias.target, named)?;
    inside.push(item);
    let target = expand_in(signature, copied, hidden, inside);
    inside.pop();
    Some(target)
}

/// Copies the type `ty` of the alias `from` into `to`, with the arguments of `named` for its
/// type parameters.
fn copy(to: &mut Signature, from: &Signature, ty: TypeId, named: &Named<'_>) -> Option<TypeId> {
    let mut all = |types: &[TypeId]| {
        let types = types.iter().map(|ty| copy(to, from, *ty, named));
        types.collect::<Option<Box<[TypeId]>>>()
    };
    let content = match &from.types[ty].content {
        TypeRef::Error(error) => TypeRef::Error(*error),
        TypeRef::Primitive(primitive) => TypeRef::Primitive(*primitive),
        TypeRef::Param(parameter) => return named.arguments.get(parameter.position()).copied(),
        TypeRef::Associated(parameter, name) => {
            let argument = *named.arguments.get(parameter.position())?;
            let TypeRef::Param(argument) = to.types[argument].content else {
                return None;
            };
            TypeRef::Associated(argument, *name)
        }
        // An alias is not in an implementation, so it has no `Self`.
        TypeRef::Own(_) | TypeRef::Chosen(..) => return None,
        TypeRef::Named(item, arguments) => TypeRef::Named(*item, all(arguments)?),
        TypeRef::Array(element) => TypeRef::Array(copy(to, from, *element, named)?),
        TypeRef::WithModes(modes, inner) => {
            TypeRef::WithModes(modes.clone(), copy(to, from, *inner, named)?)
        }
        TypeRef::Tuple(parts) => TypeRef::Tuple(all(parts)?),
        TypeRef::Function(function) => TypeRef::Function(Box::new(FunctionType {
            parameters: all(&function.parameters)?.into_vec(),
            result: copy(to, from, function.result, named)?,
            effects: copy_row(to, from, &function.effects, named)?,
        })),
        TypeRef::Row(row) => TypeRef::Row(copy_row(to, from, row, named)?),
    };
    let node = named.node;
    Some(to.types.alloc(Located { content, node }))
}

/// Copies a row of the alias `from`. A type parameter for further effects becomes the effects of
/// its argument.
fn copy_row(to: &mut Signature, from: &Signature, row: &Row, named: &Named<'_>) -> Option<Row> {
    let mut effects = Vec::new();
    for effect in &row.effects {
        let arguments = effect.arguments.iter();
        let arguments = arguments.map(|ty| copy(to, from, *ty, named));
        effects.push(EffectRef {
            effect: effect.effect,
            arguments: arguments.collect::<Option<_>>()?,
            node: named.node,
        });
    }
    let mut variable = None;
    if let Some(parameter) = row.variable {
        let argument = *named.arguments.get(parameter.position())?;
        match &to.types[argument].content {
            TypeRef::Param(argument) => variable = Some(*argument),
            TypeRef::Row(more) => {
                effects.extend(more.effects.iter().cloned());
                variable = more.variable;
            }
            TypeRef::Error(_)
            | TypeRef::Primitive(_)
            | TypeRef::Array(_)
            | TypeRef::Named(..)
            | TypeRef::Associated(..)
            | TypeRef::Own(_)
            | TypeRef::Chosen(..)
            | TypeRef::Tuple(_)
            | TypeRef::Function(_)
            | TypeRef::WithModes(..) => return None,
        }
    }
    Some(Row {
        effects: effects.into(),
        variable,
        error: row.error,
    })
}
