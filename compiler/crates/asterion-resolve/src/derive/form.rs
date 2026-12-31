//! How a type with `deriving` is written.

use asterion_span::SymbolTable;
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};

use crate::derive::signature::Derivable;
use crate::types::outside::{NameStyle, Outside, wire};

/// Whether the type wraps another: `opaque type A = B`
pub(crate) fn is_wrapper(item: &ast::TypeDecl) -> bool {
    item.opaque().is_some() && item.fields().is_none() && item.variants().next().is_none()
}

/// `opaque type A = B`
pub(super) fn is_opaque_around(syntax: &ast::Item) -> bool {
    matches!(syntax, ast::Item::TypeDecl(item) if is_wrapper(item))
}

/// `opaque type A = ...`
pub(super) fn is_opaque(syntax: &ast::Item) -> bool {
    matches!(syntax, ast::Item::TypeDecl(item) if item.opaque().is_some())
}

/// `type A = { ... }`
pub(super) fn is_open_record(syntax: &ast::Item) -> bool {
    let ast::Item::TypeDecl(item) = syntax else {
        return false;
    };
    item.opaque().is_none() && item.fields().is_some()
}

/// Why a value of a type has no form outside, if it has none (TYP-26, TYP-102).
pub(crate) enum NoForm {
    /// A variant holds a value without a name. `example` is the variant with one.
    NamelessValue { variant: String, example: String },
    /// A variant holds something, so its name needs a field, and nothing says which.
    NoTag { variant: String },
    /// A field of the variant has the name of the one for the variant itself.
    TagIsAField { variant: String },
}

/// Why the values of a type have no form outside, if they have none, for a derived trait that knows
/// `outside`. What is in them is for the checker.
pub(crate) fn no_form(
    item: &ast::TypeDecl,
    outside: Outside,
    symbols: &SymbolTable,
) -> Option<NoForm> {
    let named = item.variants().filter(|it| it.other_names().is_none());
    let named = named.filter_map(|it| Some((it.name()?.text().to_owned(), it)));
    let named: Vec<_> = named.collect();
    for (name, variant) in &named {
        let payload = variant.payload();
        let values: Vec<_> = payload.iter().flat_map(ast::TupleType::elements).collect();
        if !values.is_empty() {
            return Some(NoForm::NamelessValue {
                variant: name.clone(),
                example: with_names(name, &values),
            });
        }
    }
    let tag = outside.tag.map(|tag| symbols.text(tag));
    let mut all = named.into_iter();
    if let Some(tag) = tag {
        let (variant, _) = all.find(|(_, it)| fields_of(it, outside.style).contains(&tag))?;
        Some(NoForm::TagIsAField { variant })
    } else {
        let (variant, _) = all.find(|(_, it)| !fields_of(it, None).is_empty())?;
        Some(NoForm::NoTag { variant })
    }
}

/// The names of the fields of a variant outside.
fn fields_of(variant: &ast::Variant, style: Option<NameStyle>) -> Vec<String> {
    let fields = variant.fields();
    let fields = fields.iter().flat_map(ast::FieldList::fields);
    let names = fields.filter_map(|field| {
        let own = wire::own_name(field.outside().as_ref());
        Some(wire::name(style, field.name()?.text(), own.as_deref()))
    });
    names.collect()
}

/// A variant whose values have names: `Paid { value: Decimal }`.
fn with_names(variant: &str, values: &[ast::Type]) -> String {
    let names: &[&str] = match values {
        [_] => &["value"],
        _ => &["first", "second", "third", "fourth"],
    };
    let mut fields = Vec::new();
    for (position, ty) in values.iter().enumerate() {
        let name = names.get(position);
        let name = name.map_or_else(|| format!("value_{}", position + 1), |it| (*it).to_owned());
        fields.push(format!("{name}: {}", ty.syntax().text()));
    }
    format!("{variant} {{ {} }}", fields.join(", "))
}

/// Whether a value is only the name of its variant outside, which has no field of its own there.
pub(crate) fn is_a_name(item: &ast::TypeDecl, derived: &ast::DerivedTrait) -> bool {
    let is_only_a_name = item.variants().next().is_none() || has_only_names(item);
    item.fields().is_none() && is_only_a_name && derived.setting("tag").is_none()
}

/// A sum type whose variants all hold nothing. Without a `tag`, a value is a text outside (TYP-26). A
/// variant that takes all other names does not count (TYP-81).
pub(super) fn has_only_names(item: &ast::TypeDecl) -> bool {
    let holds_nothing = |variant: ast::Variant| {
        let fields = variant.fields().into_iter().flat_map(|list| list.fields());
        let values = variant.payload().into_iter();
        let values = values.flat_map(|payload| payload.elements());
        fields.count() + values.count() == 0
    };
    let mut named = item.variants().filter(|it| it.other_names().is_none());
    item.variants().next().is_some() && named.all(holds_nothing)
}

/// Why a trait cannot be derived for a type, with the rule that says so.
pub(super) struct Refusal {
    pub(super) rule: SpecRule,
    pub(super) message: String,
}

/// Why a type with a variant that takes all other names cannot have the trait, if it cannot (TYP-81,
/// TYP-82).
pub(super) fn not_with_other_names(
    syntax: &ast::Item,
    of: Derivable,
    outside: Outside,
) -> Option<Refusal> {
    let ast::Item::TypeDecl(item) = syntax else {
        return None;
    };
    let others = item.variants().find(|it| it.other_names().is_some())?;
    let name = others.name()?;
    let name = name.text();
    if of == Derivable::Arguments {
        return Some(Refusal {
            rule: SpecRule::TYP_82,
            message: format!(
                "`{name}` accepts every word, but the options of a program are a fixed list that \
                 its help shows; read the option into a type without `as _`"
            ),
        });
    }
    let reading = of.reading_half()?;
    let message = if others.payload().is_none() && others.fields().is_none() {
        format!(
            "`{name}` does not keep the name that it was read from, so it cannot be written; \
             write `{name}(String) as _`, which keeps it, or derive only `{reading}`"
        )
    } else if !has_only_names(item) || outside.tag.is_some() {
        format!(
            "`{name}` keeps only the name of what came and not its fields, so it cannot be written \
             as it was; derive only `{reading}`, and write values of a type without `as _`"
        )
    } else {
        return None;
    };
    Some(Refusal {
        rule: SpecRule::TYP_81,
        message,
    })
}

/// Why a type cannot be derived as a row of a database, if it cannot.
pub(super) fn not_a_row(syntax: &ast::Item, of: Derivable) -> Option<&'static str> {
    if is_open_record(syntax) {
        return None;
    }
    let is_one_value = is_opaque_around(syntax)
        || matches!(syntax, ast::Item::TypeDecl(item) if has_only_names(item));
    match of {
        Derivable::FromRow if is_one_value => None,
        Derivable::FromRow => Some(
            "a row is read as a record that is not `opaque`, whose fields are the columns, or as a \
             type that is read from one column",
        ),
        Derivable::ToRow => Some(
            "a row is written from a record that is not `opaque`, whose fields are the columns",
        ),
        Derivable::Eq
        | Derivable::Ord
        | Derivable::Debug
        | Derivable::Display
        | Derivable::Encode
        | Derivable::Decode
        | Derivable::Shaped
        | Derivable::FromColumn
        | Derivable::ToSql
        | Derivable::Arguments
        | Derivable::Arbitrary => None,
    }
}

/// Why a type cannot be derived as one value of a database, if it cannot.
pub(super) fn not_one_value(syntax: &ast::Item, of: Derivable) -> Option<&'static str> {
    let is_choice = matches!(syntax, ast::Item::TypeDecl(item) if has_only_names(item));
    if is_choice || is_opaque_around(syntax) && of == Derivable::FromColumn {
        return None;
    }
    if of == Derivable::FromColumn {
        Some(
            "`FromColumn` reads one value, so it can be derived only for an `opaque` type around \
             another type, or for a type whose variants all have no fields",
        )
    } else if of == Derivable::ToSql {
        Some(
            "`ToSql` writes one value, so it can be derived only for an `opaque` type around \
             another type, or for a type whose variants all have no fields",
        )
    } else {
        None
    }
}

/// `type A = B`
pub(super) fn is_alias(syntax: &ast::Item) -> bool {
    let ast::Item::TypeDecl(item) = syntax else {
        return false;
    };
    item.opaque().is_none() && item.fields().is_none() && item.variants().next().is_none()
}

/// The type parameters in the name of an implementation: `[A, B]`.
pub(crate) fn names_of(generics: Option<&ast::GenericParams>) -> String {
    let params = generics.into_iter().flat_map(ast::GenericParams::params);
    let names = params.filter_map(|param| param.name());
    let names: Vec<_> = names.map(|name| name.text().to_owned()).collect();
    if names.is_empty() {
        return String::new();
    }
    format!("[{}]", names.join(","))
}
