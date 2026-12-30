//! What a name of the old library is.

use asterion_syntax::ast::{AstNode, Fn, Item, ParamList, SourceFile, Type};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

/// A declaration, or a part of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Declared {
    /// The module that has it.
    pub(crate) module: String,
    pub(crate) name: String,
    pub(crate) what: What,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum What {
    /// The module itself.
    Module,
    /// A type, an effect, a trait, or a value.
    Alone,
    /// A function, with the type that it is written for. This type is of the same module, and
    /// code can write it before the function: `Date.parse(text)`.
    Function(Option<String>),
    /// A variant, a field, an operation, or a function of a trait.
    Member(String),
    /// A parameter of a function.
    Label(String),
}

/// What the name `token` of the module `module` declares.
pub(crate) fn declared(module: &str, token: &SyntaxToken) -> Option<Declared> {
    let node = token.parent()?;
    let item = node.ancestors().filter_map(Item::cast).last()?;
    let owner = || name_of(&item).map(|name| name.text().to_owned());
    let kind = node.kind();
    let what = if kind == SyntaxKind::Param {
        What::Label(owner()?)
    } else if matches!(kind, SyntaxKind::Variant | SyntaxKind::Field) {
        What::Member(owner()?)
    } else if let Some(function) = Fn::cast(node.clone()) {
        if matches!(item, Item::Effect(_) | Item::Trait(_)) {
            What::Member(owner()?)
        } else {
            What::Function(type_of(&function))
        }
    } else if item.syntax() == &node {
        What::Alone
    } else {
        return None;
    };
    Some(Declared {
        module: module.to_owned(),
        name: token.text().to_owned(),
        what,
    })
}

/// The name of a declaration.
pub(crate) fn name_of(item: &Item) -> Option<SyntaxToken> {
    match item {
        Item::Fn(function) => function.name(),
        Item::TypeDecl(declared) => declared.name(),
        Item::BuiltInType(declared) => declared.name(),
        Item::Effect(declared) => declared.name(),
        Item::Trait(declared) => declared.name(),
        Item::Const(value) => value.name(),
        Item::Impl(_) | Item::Extern(_) | Item::Test(_) => None,
    }
}

/// The type of the module that a function takes first, or that it gives.
fn type_of(function: &Fn) -> Option<String> {
    let file = function.syntax().ancestors().last()?;
    let own = own_types(&file);
    let parameters = function.params();
    let mut parameters = parameters.iter().flat_map(ParamList::params);
    let first = parameters.next().and_then(|first| first.annotation());
    let first = first.and_then(|first| head(&first));
    if let Some(first) = first.filter(|first| own.contains(first)) {
        return Some(first);
    }
    // `Option[Date]` is about a date as well.
    let result = function.return_type()?;
    let names = result.syntax().descendants();
    let mut names = names.filter(|node| node.kind() == SyntaxKind::TypeName);
    names.find_map(|name| own.iter().find(|own| name.text() == own.as_str()).cloned())
}

/// The types that a file declares.
fn own_types(file: &SyntaxNode) -> Vec<String> {
    let mut own = Vec::new();
    let items = SourceFile::cast(file.clone());
    for item in items.iter().flat_map(SourceFile::items) {
        if let Item::TypeDecl(declared) = &item {
            own.extend(declared.name());
        } else if let Item::Extern(block) = &item {
            let types = block.members().into_iter();
            own.extend(
                types
                    .flat_map(|types| types.built_in())
                    .filter_map(|ty| ty.name()),
            );
        }
    }
    own.iter().map(|name| name.text().to_owned()).collect()
}

/// The name of a type without `local` before it and without its arguments.
fn head(ty: &Type) -> Option<String> {
    match ty {
        Type::ModeType(inner) => head(&inner.inner()?),
        Type::PathType(path) => Some(path.name()?.name()?.text().to_owned()),
        Type::TupleType(_) | Type::FnType(_) => None,
    }
}

/// The code before a token, without spaces and comments.
pub(crate) fn before(token: &SyntaxToken) -> Option<SyntaxToken> {
    let mut found = token.prev_token();
    while let Some(other) = found.take_if(|other| other.kind().is_trivia()) {
        found = other.prev_token();
    }
    found
}

/// The code after a token, without spaces and comments.
pub(crate) fn after(token: &SyntaxToken) -> Option<SyntaxToken> {
    let mut found = token.next_token();
    while let Some(other) = found.take_if(|other| other.kind().is_trivia()) {
        found = other.next_token();
    }
    found
}
