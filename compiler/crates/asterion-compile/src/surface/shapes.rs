//! Questions about the types in a signature: which type parameters they mention, and whether
//! other packages can name them.

use std::mem;

use asterion_resolve::{
    EffectRef, FunctionType, Located, ParamId, Row, Signature, SignatureKind, Takes, Target,
    TypeDefinition, TypeId, TypeRef, Variant,
};
use asterion_span::{ItemId, NodeId, Symbol};

use crate::project::Project;

/// The name of a field or a variant, with that for the outside if it is another one: a change of it
/// changes the JSON (TYP-67).
pub(crate) fn with_outside(project: &Project<'_>, name: Symbol, outside: Symbol) -> String {
    let written = project.text(name);
    if name == outside {
        written
    } else {
        format!("{written} as \"{}\"", project.text(outside))
    }
}

/// A variant as it is `written`, with `as _` if it takes all other names (TYP-80).
pub(crate) fn with_other_names(variant: &Variant, written: String) -> String {
    match variant.takes {
        Ok(Takes::AllOthers) => format!("{written} as _"),
        Ok(Takes::OneName) | Err(_) => written,
    }
}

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

/// How many orders of the type parameters are tried at most.
const ORDERS: usize = 24;

/// The type parameters that were found, in their order.
struct Order {
    found: Vec<ParamId>,
    /// Which of the ways to order effects that look the same is taken. What is left of it after
    /// all of them is not zero if there are fewer ways.
    choice: usize,
}

impl Order {
    /// Puts effects that look the same into the order that `choice` says.
    fn arrange(&mut self, same: &mut [&EffectRef]) {
        // More would be more orders than are tried.
        if same.len() > 4 {
            return;
        }
        let ways: usize = (1..=same.len()).product();
        let mut pick = self.choice % ways;
        self.choice /= ways;
        for first in 0..same.len() {
            let rest: usize = (1..same.len() - first).product();
            if let Some(moved) = same.get_mut(first..=first + pick / rest) {
                moved.rotate_right(1);
            }
            pick %= rest;
        }
    }
}

/// The orders that the type parameters of an implementation can be written in: the order in
/// which they first appear in `target`, followed by those that do not appear there. There are
/// several when a row has one effect twice and the arguments look the same, as in
/// `Fail[A], Fail[B]`, because a row has no order. At most [`ORDERS`] are given.
pub(crate) fn parameter_orders(
    signature: &Signature,
    target: TypeId,
    name_of: &dyn Fn(ItemId) -> String,
) -> Vec<Vec<ParamId>> {
    let mut orders = Vec::new();
    for choice in 0..ORDERS {
        let mut order = Order {
            found: Vec::new(),
            choice,
        };
        collect_type_parameters(signature, target, name_of, &mut order);
        // Every way was tried.
        if order.choice != 0 {
            break;
        }
        for position in 0..signature.generics.len() {
            remember_parameter(ParamId::new(position), &mut order);
        }
        if !orders.contains(&order.found) {
            orders.push(order.found);
        }
    }
    orders
}

/// Adds the type parameters in `ty` to `order` when they are not there yet.
fn collect_type_parameters(
    signature: &Signature,
    ty: TypeId,
    name_of: &dyn Fn(ItemId) -> String,
    order: &mut Order,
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
    order: &mut Order,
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
    let groups = effects.chunk_by_mut(|one, other| key(one) == key(other));
    for same in groups {
        order.arrange(same);
    }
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

fn remember_parameter(parameter: ParamId, order: &mut Order) {
    if !order.found.contains(&parameter) {
        order.found.push(parameter);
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

/// How many types a type without its aliases can have. A larger one is written with its aliases,
/// so that the work has a limit (ARC-20).
const EXPANDED: usize = 10_000;

/// What is known while aliases are replaced.
struct Replacing<'view> {
    alias_of: &'view dyn Fn(ItemId) -> Option<Alias>,
    /// The aliases that are being replaced right now.
    inside: Vec<ItemId>,
    /// How many types the signature may have at most.
    limit: usize,
}

/// The type `ty` of `signature` with every alias replaced by the type that it stands for, because
/// an alias is only another name for it. The new types are added to `signature`. A type that
/// would get too large stays as it is.
pub(crate) fn expand(
    signature: &mut Signature,
    ty: TypeId,
    alias_of: &dyn Fn(ItemId) -> Option<Alias>,
) -> TypeId {
    let mut replacing = Replacing {
        alias_of,
        inside: Vec::new(),
        limit: signature.types.len().saturating_add(EXPANDED),
    };
    let expanded = expand_in(signature, ty, &mut replacing);
    let mut left = EXPANDED;
    if signature.types.len() < replacing.limit && is_small(signature, expanded, &mut left) {
        expanded
    } else {
        ty
    }
}

/// Replaces the aliases in the types that the bounds of the type parameters fix.
pub(crate) fn expand_bounds(signature: &mut Signature, alias_of: &dyn Fn(ItemId) -> Option<Alias>) {
    let mut generics = mem::take(&mut signature.generics);
    let bounds = generics.iter_mut().flat_map(|generic| &mut generic.bounds);
    let bindings = bounds.flat_map(|bound| &mut bound.bindings);
    for binding in bindings {
        binding.ty = expand(signature, binding.ty, alias_of);
    }
    signature.generics = generics;
}

/// Whether the type, written out, has at most `left` parts. Parts can be shared, so the type
/// can be much larger than the number of types in the signature.
fn is_small(signature: &Signature, ty: TypeId, left: &mut usize) -> bool {
    let Some(rest) = left.checked_sub(1) else {
        return false;
    };
    *left = rest;
    let mut all = |types: &[TypeId]| types.iter().all(|ty| is_small(signature, *ty, left));
    let mut row = |row: &Row| row.effects.iter().all(|effect| all(&effect.arguments));
    match &signature.types[ty].content {
        TypeRef::Error(_) | TypeRef::Primitive(_) | TypeRef::Param(_) | TypeRef::Associated(..) => {
            true
        }
        TypeRef::Named(_, arguments) => all(arguments),
        TypeRef::Array(inner)
        | TypeRef::Own(inner)
        | TypeRef::Chosen(inner, _, _)
        | TypeRef::WithModes(_, inner) => all(&[*inner]),
        TypeRef::Tuple(parts) => all(parts),
        TypeRef::Function(function) => {
            row(&function.effects) && all(&function.parameters) && all(&[function.result])
        }
        TypeRef::Row(effects) => row(effects),
    }
}

fn expand_in(signature: &mut Signature, ty: TypeId, replacing: &mut Replacing<'_>) -> TypeId {
    if signature.types.len() >= replacing.limit {
        return ty;
    }
    let Located { content, node } = signature.types[ty].clone();
    let mut expand = |ty: TypeId| expand_in(signature, ty, replacing);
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
            if let Some(target) = target_of(signature, &named, replacing) {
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

/// What an alias stands for with these arguments. `None` if `named` is no alias, or if it
/// cannot be written without it.
fn target_of(
    signature: &mut Signature,
    named: &Named<'_>,
    replacing: &mut Replacing<'_>,
) -> Option<TypeId> {
    let item = named.item;
    if replacing.inside.contains(&item) {
        return None;
    }
    let alias = (replacing.alias_of)(item)?;
    let mut target = Target {
        types: &mut signature.types,
        arguments: named.arguments,
        node: named.node,
    };
    let copied = asterion_resolve::copy_type(&mut target, &alias.signature.types, alias.target)?;
    replacing.inside.push(item);
    let target = expand_in(signature, copied, replacing);
    replacing.inside.pop();
    Some(target)
}
