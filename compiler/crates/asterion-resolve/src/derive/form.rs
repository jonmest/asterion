//! How a type with `deriving` is written.

use asterion_spec::SpecRule;
use asterion_syntax::ast;

use crate::derive::signature::Derivable;
use crate::types::outside::{self, NameStyle};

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

/// A variant with a field `type`, where JSON has the name of the variant (TYP-26), if the names are
/// written as `style` says.
pub(super) fn variant_with_type(syntax: &ast::Item, style: Option<NameStyle>) -> Option<String> {
    let ast::Item::TypeDecl(item) = syntax else {
        return None;
    };
    let has_type = |variant: &ast::Variant| {
        let fields = variant.fields();
        let mut fields = fields.iter().flat_map(ast::FieldList::fields);
        fields.any(|field| {
            let own = outside::own_name(field.outside().as_ref());
            let name = field.name();
            name.is_some_and(|name| outside::name(style, name.text(), own.as_deref()) == "type")
        })
    };
    let variant = item.variants().find(has_type)?;
    Some(variant.name()?.text().to_owned())
}

/// A sum type whose variants all hold nothing, so that a value is a text outside (TYP-26). One that
/// takes all other names does not count (TYP-81).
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
pub(super) fn not_with_other_names(syntax: &ast::Item, of: Derivable) -> Option<Refusal> {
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
                "the help of a program lists what can be given, and `{name}` would take every \
                 other word too; read the option into a type without `as _`"
            ),
        });
    }
    let reading = of.reading_half()?;
    let message = if others.payload().is_none() && others.fields().is_none() {
        format!(
            "`{name}` does not keep the name that it was read from, so it cannot be written; \
             write `{name}(String) as _`, which keeps it, or derive only `{reading}`"
        )
    } else if !has_only_names(item) {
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
             type that one column holds",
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
            "a column is read as one value, so only an `opaque` type around another type and a sum \
             type whose variants all hold nothing derive `FromColumn`",
        )
    } else if of == Derivable::ToSql {
        Some(
            "a query takes one value, so only an `opaque` type around another type and a sum type \
             whose variants all hold nothing derive `ToSql`",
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
