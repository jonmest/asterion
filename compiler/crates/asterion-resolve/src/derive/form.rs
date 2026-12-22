//! How a type with `deriving` is written.

use asterion_syntax::ast;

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

/// A variant with a field `type`, where JSON has the name of the variant (TYP-26).
pub(super) fn variant_with_type(syntax: &ast::Item) -> Option<String> {
    let ast::Item::TypeDecl(item) = syntax else {
        return None;
    };
    let has_type = |variant: &ast::Variant| {
        let fields = variant.fields();
        let mut fields = fields.iter().flat_map(ast::FieldList::fields);
        fields.any(|field| field.name().is_some_and(|name| name.text() == "type"))
    };
    let variant = item.variants().find(has_type)?;
    Some(variant.name()?.text().to_owned())
}

/// A sum type whose variants all hold nothing, so that a value is a text outside (TYP-26).
pub(super) fn has_only_names(item: &ast::TypeDecl) -> bool {
    let holds_nothing = |variant: ast::Variant| {
        let fields = variant.fields().into_iter().flat_map(|list| list.fields());
        let values = variant.payload().into_iter();
        let values = values.flat_map(|payload| payload.elements());
        fields.count() + values.count() == 0
    };
    item.variants().next().is_some() && item.variants().all(holds_nothing)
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
