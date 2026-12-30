//! The declarations of a file as a tree, for the outline of an editor.

use asterion_span::TextRange;
use asterion_syntax::SyntaxNode;
use asterion_syntax::ast::{self, AstNode, Item, MemberList};

use crate::files;
use crate::project::places;

/// A declaration in the outline of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outline {
    /// Its name, such as `view`, `Note`, `impl Show for Note`, or the text of a test.
    pub name: String,
    /// What it declares.
    pub kind: OutlineKind,
    /// The whole declaration, its doc comment included.
    pub range: TextRange,
    /// Its name.
    pub name_range: TextRange,
    /// The functions of a trait, an implementation, or an `extern` block, the operations of an
    /// effect, and the variants and fields of a type.
    pub children: Vec<Outline>,
}

/// What a declaration in the outline is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutlineKind {
    /// `fn`
    Function,
    /// `type`
    Type,
    /// A variant of a sum type.
    Variant,
    /// A field of a record.
    Field,
    /// `trait`
    Trait,
    /// `impl`
    Implementation,
    /// `effect`
    Effect,
    /// An operation of an effect.
    Operation,
    /// A top-level `let`.
    Value,
    /// `test`
    Test,
}

/// The declarations of a file, in the order of the text.
pub(crate) fn of(file: &ast::SourceFile) -> Vec<Outline> {
    let mut outline = Vec::new();
    for item in file.items() {
        match &item {
            // An `extern` block declares types and functions of the module.
            Item::Extern(block) => {
                let members = block.members().into_iter();
                outline.extend(members.flat_map(|members| {
                    let types = members.built_in();
                    let types = types.map(|ty| node(ty.syntax(), OutlineKind::Type));
                    types.chain(children(&members, OutlineKind::Function))
                }));
            }
            Item::Fn(_)
            | Item::TypeDecl(_)
            | Item::BuiltInType(_)
            | Item::Trait(_)
            | Item::Impl(_)
            | Item::Effect(_)
            | Item::Const(_)
            | Item::Test(_) => {
                outline.extend(declaration(&item));
            }
        }
    }
    outline
}

/// One declaration with its parts.
fn declaration(item: &Item) -> Option<Outline> {
    let (kind, members) = match item {
        Item::Fn(_) => (OutlineKind::Function, Vec::new()),
        Item::TypeDecl(declared) => (OutlineKind::Type, parts(declared)),
        Item::BuiltInType(_) => (OutlineKind::Type, Vec::new()),
        Item::Trait(declared) => {
            let members = declared
                .members()
                .map(|members| children(&members, OutlineKind::Function));
            (OutlineKind::Trait, members.unwrap_or_default())
        }
        Item::Impl(declared) => {
            let members = declared
                .members()
                .map(|members| children(&members, OutlineKind::Function));
            (OutlineKind::Implementation, members.unwrap_or_default())
        }
        Item::Effect(declared) => {
            let members = declared
                .members()
                .map(|members| children(&members, OutlineKind::Operation));
            (OutlineKind::Effect, members.unwrap_or_default())
        }
        Item::Const(_) => (OutlineKind::Value, Vec::new()),
        Item::Test(_) => (OutlineKind::Test, Vec::new()),
        Item::Extern(_) => return None,
    };
    let mut outline = node(item.syntax(), kind);
    outline.name = name(item).unwrap_or(outline.name);
    outline.children = members;
    Some(outline)
}

/// The name of a declaration that is not one word.
fn name(item: &Item) -> Option<String> {
    let text = match item {
        Item::Impl(declared) => {
            let header = places::header(declared.syntax());
            let header = header.lines().next().unwrap_or_default();
            return Some(header.trim_end_matches(['{', ' ']).to_owned());
        }
        Item::Test(test) => test.name()?.syntax().to_string(),
        Item::Fn(_)
        | Item::TypeDecl(_)
        | Item::BuiltInType(_)
        | Item::Trait(_)
        | Item::Effect(_)
        | Item::Const(_)
        | Item::Extern(_) => return None,
    };
    Some(files::one_line(&text))
}

/// The variants and fields of a type.
fn parts(declared: &ast::TypeDecl) -> Vec<Outline> {
    let fields = declared.fields().into_iter().flat_map(|list| list.fields());
    let fields = fields.map(|field| node(field.syntax(), OutlineKind::Field));
    let variants = declared.variants().map(|variant| {
        let mut outline = node(variant.syntax(), OutlineKind::Variant);
        let fields = variant.fields().into_iter().flat_map(|list| list.fields());
        let fields = fields.map(|field| node(field.syntax(), OutlineKind::Field));
        outline.children = fields.collect();
        outline
    });
    fields.chain(variants).collect()
}

/// The functions of a trait, an implementation, or an `extern` block, or the operations of an
/// effect.
fn children(members: &MemberList, kind: OutlineKind) -> Vec<Outline> {
    let functions = members.functions();
    functions
        .map(|function| node(function.syntax(), kind))
        .collect()
}

/// A node with a name, without parts.
fn node(node: &SyntaxNode, kind: OutlineKind) -> Outline {
    let range = node.text_range();
    let (name, name_range) = match places::name_token(node) {
        Some(token) => (token.text().to_owned(), token.text_range()),
        None => (String::new(), places::trimmed(node)),
    };
    Outline {
        name,
        kind,
        range,
        name_range,
        children: Vec::new(),
    }
}
