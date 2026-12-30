//! What the dependencies of a program can do (PKG-11, PKG-12).

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_check::Context;
use asterion_resolve::{
    Abstraction, Binding, FunctionSignature, Implementation, ItemKind, Modules, PackageId, Payload,
    Row, Signature, SignatureKind, TypeDefinition, TypeId, TypeRef, Visibility,
};
use asterion_span::ItemId;

use crate::project::Project;
use crate::project::checking::FindChecked;
use crate::surface::shapes;

/// What a dependency of a program can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audited {
    /// The name of the package.
    pub name: String,
    /// The system effects that its public functions use, sorted.
    pub effects: Vec<String>,
    /// Whether it contains `extern` declarations, which can do what no effect shows.
    pub has_foreign_code: bool,
    /// The modules with them, as they are imported, such as `ui/page`. Sorted.
    pub foreign_modules: Vec<String>,
}

/// Looks at every package of the program except the program itself and the standard library, in
/// the order of the packages.
pub(crate) fn audit<'program>(
    project: &Project<'_>,
    modules: &Modules,
    context: &Context<'_>,
    declarations: impl Iterator<Item = (ItemId, &'program Signature)>,
) -> Audit {
    let mut effects: BTreeMap<PackageId, BTreeSet<String>> = BTreeMap::new();
    let mut foreign: BTreeMap<PackageId, BTreeSet<String>> = BTreeMap::new();
    let mut public_functions = Vec::new();
    let declarations: Vec<_> = declarations.collect();
    let written = declarations.iter().map(|(_, signature)| *signature);
    let written: Vec<_> = written.filter(|signature| is_written(signature)).collect();
    for (id, signature) in declarations {
        let package = modules.package_of(id.file);
        // Nobody asks what the standard library uses, and it is most of the declarations.
        if package == PackageId::LIBRARY {
            continue;
        }
        let Some(item) = project.item(id) else {
            continue;
        };
        if let ItemKind::ExternFunction(_) = item.kind {
            let module = modules.path_of(id.file).unwrap_or_default();
            foreign.entry(package).or_default().insert(module);
        }
        if !is_public_signature(project, context, id, signature) {
            continue;
        }
        if package == PackageId::PROGRAM
            && matches!(signature.kind, SignatureKind::Function(_))
            && !modules.is_test_file(id.file)
        {
            public_functions.push(id);
        }
        let used = collect_effects(project, context, id, signature, &written);
        if !used.is_empty() {
            effects.entry(package).or_default().extend(used);
        }
    }
    let own = effects.remove(&PackageId::PROGRAM).unwrap_or_default();
    let packages = project.packages.iter();
    let dependencies = packages.filter(|link| link.package != PackageId::PROGRAM);
    let audited = dependencies.filter_map(|link| {
        let effects = effects.remove(&link.package).unwrap_or_default();
        Some(Audited {
            name: link.name.clone()?,
            effects: effects.into_iter().collect(),
            has_foreign_code: foreign.contains_key(&link.package),
            foreign_modules: foreign
                .get(&link.package)
                .map(|modules| modules.iter().cloned().collect())
                .unwrap_or_default(),
        })
    });
    Audit {
        own,
        packages: audited.collect(),
        public_functions,
    }
}

/// Whether other packages can see the signature of this declaration. That includes functions of
/// public implementations, which have no visibility of their own.
fn is_public_signature(
    project: &Project<'_>,
    context: &Context<'_>,
    id: ItemId,
    signature: &Signature,
) -> bool {
    let Some(item) = project.item(id) else {
        return false;
    };
    if item.audience(context.names.program.modules) == Visibility::Public {
        return true;
    }
    if matches!(&item.kind, ItemKind::Impl) {
        return implementation_is_public(project, context, id);
    }
    let Some(enclosing) = signature.enclosing else {
        return false;
    };
    let Some(owner) = project.item(enclosing.item) else {
        return false;
    };
    matches!(&owner.kind, ItemKind::Impl)
        && implementation_is_public(project, context, enclosing.item)
}

/// Whether other packages can name both the trait and the type of an implementation.
fn implementation_is_public(project: &Project<'_>, context: &Context<'_>, id: ItemId) -> bool {
    let Some(signature) = (context.signatures)(id) else {
        return false;
    };
    let SignatureKind::Impl(implementation) = &signature.kind else {
        return false;
    };
    let Some(of) = implementation.of.ok() else {
        return false;
    };
    let is_public = |item: ItemId| {
        project
            .item(item)
            .is_some_and(|item| item.audience(context.names.program.modules) == Visibility::Public)
    };
    let trait_is_public = is_public(of);
    let alias_of = |item| shapes::alias_of(context.signatures, item);
    // As when packages are compared: an alias is the type that it stands for.
    let mut signature = signature.clone();
    let target = shapes::expand(&mut signature, implementation.target, &alias_of);
    trait_is_public && shapes::nameable_type(&signature, target, &is_public, &alias_of)
}

/// The system effects collected from one public declaration, and the aliases already visited.
#[derive(Default)]
struct UsedEffects {
    effects: BTreeSet<String>,
    aliases: Vec<ItemId>,
}

/// Whether `id` declares an `opaque` type, whose wrapped type other packages cannot see.
fn is_opaque_type(project: &Project<'_>, id: ItemId) -> bool {
    project
        .item(id)
        .is_some_and(|item| matches!(item.kind, ItemKind::Type(_, Abstraction::Opaque)))
}

/// The system effects in every public row of this signature, including rows inside its types.
fn collect_effects(
    project: &Project<'_>,
    context: &Context<'_>,
    id: ItemId,
    signature: &Signature,
    written: &[&Signature],
) -> BTreeSet<String> {
    let mut found = UsedEffects::default();
    for generic in &signature.generics {
        for bound in &generic.bounds {
            collect_bindings(project, context, signature, &bound.bindings, &mut found);
        }
    }
    match &signature.kind {
        SignatureKind::Function(function) => {
            collect_function(project, context, signature, function, &mut found);
        }
        SignatureKind::Type(definition, _) => {
            if !is_opaque_type(project, id) {
                collect_definition(project, context, signature, definition, &mut found);
            }
        }
        SignatureKind::Const(ty) => {
            collect_type(project, context, signature, *ty, &mut found);
        }
        SignatureKind::Effect(operations) => {
            for operation in operations {
                collect_function(project, context, signature, &operation.function, &mut found);
            }
        }
        SignatureKind::Trait(declared) => {
            for bound in &declared.required {
                collect_bindings(project, context, signature, &bound.bindings, &mut found);
            }
        }
        SignatureKind::Impl(implementation) => {
            collect_type(
                project,
                context,
                signature,
                implementation.target,
                &mut found,
            );
            collect_bindings(
                project,
                context,
                signature,
                &implementation.types,
                &mut found,
            );
            collect_inherited(project, context, implementation, &mut found);
            let chosen = chosen_inside(context, signature, written);
            for (other, types) in chosen {
                collect_bindings(project, context, other, types, &mut found);
            }
        }
        // The functions that use the name of several effects have these in their own rows.
        SignatureKind::Test
        | SignatureKind::EffectName(_)
        | SignatureKind::TraitName(_)
        | SignatureKind::Unsupported => {}
    }
    found.effects
}

/// Adds the effects of the functions that an implementation does not write itself: those with
/// code in the trait, and all of them if the implementation comes from `deriving` on an `opaque`
/// type (MOD-17). They are public functions of the package of the implementation.
fn collect_inherited(
    project: &Project<'_>,
    context: &Context<'_>,
    implementation: &Implementation,
    found: &mut UsedEffects,
) {
    let of = implementation.of.ok().and_then(context.signatures);
    let Some(SignatureKind::Trait(declared)) = of.map(|of| &of.kind) else {
        return;
    };
    let is_own = |name| implementation.members.iter().any(|own| own.name == name);
    let inherited = declared.members.iter();
    let inherited = inherited.filter(|member| !is_own(member.name));
    for member in inherited {
        let Some(signature) = (context.signatures)(member.item) else {
            continue;
        };
        if let SignatureKind::Function(function) = &signature.kind {
            collect_function(project, context, signature, function, found);
        }
        let bounds = signature
            .generics
            .iter()
            .flat_map(|generic| &generic.bounds);
        for bound in bounds {
            collect_bindings(project, context, signature, &bound.bindings, found);
        }
    }
}

/// Whether the signature is that of an implementation that someone wrote.
fn is_written(signature: &Signature) -> bool {
    matches!(&signature.kind, SignatureKind::Impl(implementation) if implementation.inside.is_none())
}

/// The types that an implementation from `deriving` on an `opaque` type takes over: those that
/// the implementations of the same trait choose which can be the one of the type inside. Which
/// one it is exactly is only known to the type checker, so more can be found than are used.
fn chosen_inside<'program>(
    context: &Context<'_>,
    signature: &Signature,
    written: &[&'program Signature],
) -> Vec<(&'program Signature, &'program [Binding])> {
    let SignatureKind::Impl(derived) = &signature.kind else {
        return Vec::new();
    };
    let Some(inside) = derived.inside else {
        return Vec::new();
    };
    let alias_of = |item| shapes::alias_of(context.signatures, item);
    let mut own = signature.clone();
    let inside = shapes::expand(&mut own, inside, &alias_of);
    let inside = &own.types[inside].content;
    let mut chosen = Vec::new();
    for other in written {
        let SignatureKind::Impl(implementation) = &other.kind else {
            continue;
        };
        let mut expanded = (*other).clone();
        let target = shapes::expand(&mut expanded, implementation.target, &alias_of);
        let target = &expanded.types[target].content;
        if implementation.of == derived.of && can_be(inside, target) {
            chosen.push((*other, implementation.types.as_slice()));
        }
    }
    chosen
}

/// Whether an implementation for `target` can be the one for the type `inside`, going by the
/// outermost part of the two types.
fn can_be(inside: &TypeRef, target: &TypeRef) -> bool {
    if matches!(target, TypeRef::Param(_)) {
        return true;
    }
    if let (TypeRef::Named(one, _), TypeRef::Named(other, _)) = (inside, target) {
        return one == other;
    }
    if let (TypeRef::Primitive(one), TypeRef::Primitive(other)) = (inside, target) {
        return one == other;
    }
    mem::discriminant(inside) == mem::discriminant(target)
}

/// Adds the effects in the types that bounds or implementations choose.
fn collect_bindings(
    project: &Project<'_>,
    context: &Context<'_>,
    signature: &Signature,
    bindings: &[Binding],
    found: &mut UsedEffects,
) {
    for binding in bindings {
        collect_type(project, context, signature, binding.ty, found);
    }
}

/// Adds the effects in a type definition that others can see.
fn collect_definition(
    project: &Project<'_>,
    context: &Context<'_>,
    signature: &Signature,
    definition: &TypeDefinition,
    found: &mut UsedEffects,
) {
    match definition {
        TypeDefinition::Record(fields) => {
            for field in fields {
                collect_type(project, context, signature, field.ty, found);
            }
        }
        TypeDefinition::Sum(variants) => {
            for variant in variants {
                match &variant.payload {
                    Payload::Nothing => {}
                    Payload::Positional(types) => {
                        for ty in types {
                            collect_type(project, context, signature, *ty, found);
                        }
                    }
                    Payload::Labeled(fields) => {
                        for field in fields {
                            collect_type(project, context, signature, field.ty, found);
                        }
                    }
                }
            }
        }
        TypeDefinition::Alias(ty) | TypeDefinition::Wrapper(ty) => {
            collect_type(project, context, signature, *ty, found);
        }
    }
}

/// Adds the effects in a function signature.
fn collect_function(
    project: &Project<'_>,
    context: &Context<'_>,
    signature: &Signature,
    function: &FunctionSignature,
    found: &mut UsedEffects,
) {
    for parameter in &function.parameters {
        collect_type(project, context, signature, parameter.ty, found);
    }
    collect_type(project, context, signature, function.result, found);
    collect_row(project, context, signature, &function.effects, found);
}

/// Adds the effects inside a type, looking through aliases.
fn collect_type(
    project: &Project<'_>,
    context: &Context<'_>,
    signature: &Signature,
    ty: TypeId,
    found: &mut UsedEffects,
) {
    match &signature.types[ty].content {
        TypeRef::Error(_) | TypeRef::Primitive(_) | TypeRef::Param(_) | TypeRef::Associated(..) => {
        }
        TypeRef::Array(element) | TypeRef::Own(element) | TypeRef::WithModes(_, element) => {
            collect_type(project, context, signature, *element, found);
        }
        TypeRef::Named(item, arguments) => {
            for argument in arguments {
                collect_type(project, context, signature, *argument, found);
            }
            if found.aliases.contains(item) {
                return;
            }
            if let Some(alias) = shapes::alias_of(context.signatures, *item) {
                found.aliases.push(*item);
                collect_type(project, context, &alias.signature, alias.target, found);
            }
        }
        TypeRef::Chosen(own, _, _) => {
            collect_type(project, context, signature, *own, found);
        }
        TypeRef::Tuple(parts) => {
            for part in parts {
                collect_type(project, context, signature, *part, found);
            }
        }
        TypeRef::Function(function) => {
            for parameter in &function.parameters {
                collect_type(project, context, signature, *parameter, found);
            }
            collect_type(project, context, signature, function.result, found);
            collect_row(project, context, signature, &function.effects, found);
        }
        TypeRef::Row(row) => collect_row(project, context, signature, row, found),
    }
}

/// Adds the effects of a row and those inside its arguments.
fn collect_row(
    project: &Project<'_>,
    context: &Context<'_>,
    signature: &Signature,
    row: &Row,
    found: &mut UsedEffects,
) {
    add_row_effects(project, context, row, &mut found.effects);
    for effect in &row.effects {
        for argument in &effect.arguments {
            collect_type(project, context, signature, *argument, found);
        }
    }
}

fn add_row_effects(
    project: &Project<'_>,
    context: &Context<'_>,
    row: &Row,
    effects: &mut BTreeSet<String>,
) {
    let used = row
        .effects
        .iter()
        .filter(|effect| context.is_system_effect(effect.effect));
    effects.extend(used.map(|effect| project.text(effect.effect.name)));
}

/// The system effects in the row of `main`, sorted. They are everything that the program can do to
/// the outside world (PRG-03).
pub(crate) fn of_main(
    project: &Project<'_>,
    context: &Context<'_>,
    checked: &FindChecked<'_>,
    main: ItemId,
) -> Vec<String> {
    let Some(signature) = (context.signatures)(main) else {
        return Vec::new();
    };
    let found = asterion_check::system_effects_of_main(signature, checked(main), context);
    let names: BTreeSet<String> = found
        .iter()
        .map(|effect| project.text(effect.name))
        .collect();
    names.into_iter().collect()
}

/// What the packages of a program can do.
pub(crate) struct Audit {
    /// The system effects that the public functions of the program itself use.
    pub(crate) own: BTreeSet<String>,
    /// The dependencies.
    pub(crate) packages: Vec<Audited>,
    /// The public functions of the program itself, in declaration order.
    pub(crate) public_functions: Vec<ItemId>,
}
