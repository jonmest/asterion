//! The names that a derived implementation uses outside of the program (TYP-67). They belong to it and not
//! to the type, because each trait can write them in another way.

use asterion_resolve::{
    Abstraction, Field, ItemKind, Outside, PackageId, Payload, SignatureKind, TypeDefinition,
};
use asterion_span::{ItemId, Symbol};
use asterion_spec::library::names;

use crate::project::Project;
use crate::surface::View;

/// How the JSON of a type is made.
#[derive(Clone, Copy, Default)]
pub(crate) struct Json {
    /// How its names are written, and which others are taken.
    pub(crate) outside: Outside,
    /// The function that checks a value which was read (MOD-21).
    pub(crate) function: Option<Symbol>,
}

/// How `Encode` and `Decode` after `deriving` make the JSON of a type.
pub(crate) fn of_json(view: View<'_>, derived: &[asterion_resolve::Derived]) -> Json {
    let mut json = Json::default();
    for one in derived {
        let is_it = |of: ItemId| {
            let mut traits = [names::ENCODE, names::DECODE].into_iter();
            traits.any(|known| view.modules.is(of, known, view.project.symbols))
        };
        if one.of.is_ok_and(is_it) {
            json.outside = Outside {
                style: json.outside.style.or(one.outside.style),
                tag: json.outside.tag.or(one.outside.tag),
                ignores_unknown: json.outside.ignores_unknown || one.outside.ignores_unknown,
            };
            json.function = json.function.or(one.function);
        }
    }
    json
}

/// The names in the type `ty` that the derived implementation of the trait `of` writes in another way
/// than the code, such as `user_id as "userId"`: a change of one changes what is outside. Nobody sees
/// those of an `opaque` type (MOD-14).
pub(crate) fn of_implementation(view: View<'_>, of: ItemId, ty: ItemId) -> Vec<String> {
    let project = view.project;
    let item = project.item(ty);
    let signature = (view.signatures)(ty).map(|signature| &signature.kind);
    let (Some(item), Some(SignatureKind::Type(definition, derived))) = (item, signature) else {
        return Vec::new();
    };
    let mut derived = derived.iter();
    let Some(derived) = derived.find(|one| one.of == Ok(of) && one.uses_names) else {
        return Vec::new();
    };
    if let ItemKind::Type(_, Abstraction::Opaque) = item.kind {
        return Vec::new();
    }
    let (style, symbols) = (derived.outside.style, project.symbols);
    let mut found = Vec::new();
    if let Some(tag) = derived.outside.tag {
        found.push(format!("tag \"{}\"", project.text(tag)));
    }
    if derived.outside.ignores_unknown {
        found.push("unknown ignored".to_owned());
    }
    let mut add = |before: &str, name: Symbol, outside: Symbol| {
        if name != outside {
            found.push(format!("{before}{}", with_outside(project, name, outside)));
        }
    };
    match definition {
        TypeDefinition::Record(fields) => {
            for field in fields {
                add("", field.name, field.outside(style, symbols));
            }
        }
        TypeDefinition::Sum(variants) => {
            for variant in variants {
                add("", variant.name, variant.outside(style, symbols));
                let before = format!("{}.", project.text(variant.name));
                let fields: &[Field] = match &variant.payload {
                    Payload::Labeled(fields) => fields,
                    Payload::Nothing | Payload::Positional(_) => &[],
                };
                for field in fields {
                    add(&before, field.name, field.outside(style, symbols));
                }
            }
        }
        TypeDefinition::Alias(_) | TypeDefinition::Wrapper(_) => {}
    }
    found
}

/// The name of a field or a variant with that for the outside.
fn with_outside(project: &Project<'_>, name: Symbol, outside: Symbol) -> String {
    format!("{} as \"{}\"", project.text(name), project.text(outside))
}

impl View<'_> {
    /// The name of a declaration with its module, such as `domain/order.Order`. A declaration of
    /// another package starts with `@`, so that its name cannot be confused with an own module.
    pub(crate) fn name(&self, id: ItemId) -> String {
        let name = self.project.text(id.name);
        let package = self.modules.package_of(id.file);
        self.named.borrow_mut().insert(package);
        // Others cannot import it, and write the name of its type before it (MOD-45).
        if self.modules.index_of(id.file).is_some() && self.modules.place_of(id) == id.file {
            let beside = &self.project.file(id.file).tree.items;
            let of = asterion_resolve::comes_with(id, beside, self.modules, self.signatures);
            if let Some(of) = of.filter(|of| *of != id) {
                return format!("{}.{name}", self.name(of));
            }
        }
        match self.modules.path_to(id) {
            Some(module) if package != PackageId::PROGRAM => format!("@{module}.{name}"),
            Some(module) => format!("{module}.{name}"),
            None => name,
        }
    }
}
