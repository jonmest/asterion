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
