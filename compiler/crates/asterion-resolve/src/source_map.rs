//! The declarations of a file, and the numbers of the nodes in them.
//!
//! Nodes and names are numbered in the order of the text. Whitespace and comments have no number, so
//! changing them changes no number either.

use asterion_span::{Anchor, FileId, ItemId, NodeId, SymbolTable, TextRange, UnorderedMap};
use asterion_syntax::ast::{self, AstNode, Item};
use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};

/// What a declaration is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parent {
    File,
    ExternBlock,
}

/// A declaration and its name in the program.
#[derive(Debug, Clone)]
pub struct Declaration {
    /// Its identity.
    pub id: ItemId,
    /// Its code. Each function in an `extern` block is a declaration of its own.
    pub syntax: Item,
    pub(crate) parent: Parent,
}

/// All declarations of a file, in the order of the text.
pub fn declarations(
    source: &ast::SourceFile,
    file: FileId,
    symbols: &SymbolTable,
) -> Vec<Declaration> {
    let mut counts = UnorderedMap::<_, u32>::default();
    let mut found = Vec::new();
    let mut add = |syntax: Item, parent| {
        let name = symbols.intern(&identity(&syntax));
        let earlier_duplicates = counts.get(&name).copied().unwrap_or(0);
        counts.insert(name, earlier_duplicates.saturating_add(1));
        let id = ItemId {
            file,
            name,
            earlier_duplicates,
        };
        found.push(Declaration { id, syntax, parent });
    };
    for item in source.items() {
        if let Item::Extern(block) = &item {
            let functions = block
                .members()
                .into_iter()
                .flat_map(|list| list.functions());
            for function in functions {
                add(Item::Fn(function), Parent::ExternBlock);
            }
        } else {
            add(item, Parent::File);
        }
    }
    found
}

/// Stands for the imports of a file, which belong to no declaration. `import` is a keyword, so no
/// declaration has this name.
pub(crate) fn imports_id(file: FileId, symbols: &SymbolTable) -> ItemId {
    ItemId {
        file,
        name: symbols.intern("import"),
        earlier_duplicates: 0,
    }
}

/// The text that identifies a declaration. A missing name becomes `?`, which nothing can refer to.
fn identity(item: &Item) -> String {
    let name = match item {
        Item::Fn(item) => item.name(),
        Item::TypeDecl(item) => item.name(),
        Item::Trait(item) => item.name(),
        Item::Effect(item) => item.name(),
        Item::Const(item) => item.name(),
        Item::Impl(item) => return format!("impl {}", impl_header(item)),
        Item::Test(item) => {
            let name = item.name().map(|name| name.syntax().to_string());
            return format!("test {}", name.unwrap_or_default());
        }
        Item::Extern(_) => None,
    };
    name.map_or_else(|| "?".to_owned(), |name| name.text().to_owned())
}

/// `Show for List[T]`, without comments and with one space between words.
fn impl_header(item: &ast::Impl) -> String {
    let text = |node: Option<&SyntaxNode>| {
        let tokens = node
            .into_iter()
            .flat_map(SyntaxNode::descendants_with_tokens);
        tokens
            .filter_map(SyntaxElement::into_token)
            .filter(|token| !token.kind().is_trivia())
            .map(|token| token.text().to_owned())
            .collect::<String>()
    };
    let trait_name = text(item.trait_name().as_ref().map(AstNode::syntax));
    let target = text(item.target().as_ref().map(AstNode::syntax));
    format!("{trait_name} for {target}")
}

/// Everything in `roots` that has a number.
fn numbered(
    roots: impl Iterator<Item = SyntaxNode>,
) -> impl Iterator<Item = (NodeId, SyntaxElement)> {
    let elements = roots.flat_map(|root| root.descendants_with_tokens());
    let named = elements.filter(|element| match element {
        SyntaxElement::Node(_) => true,
        SyntaxElement::Token(token) => {
            matches!(
                token.kind(),
                SyntaxKind::LowerIdent | SyntaxKind::UpperIdent | SyntaxKind::SelfTypeKw
            )
        }
    });
    let numbers = std::iter::successors(Some(NodeId::ROOT), |node| node.next());
    numbers.zip(named)
}

/// The number of one element of a declaration. Reads the declaration only up to there.
pub(crate) fn number_in(root: &SyntaxNode, element: &SyntaxElement) -> NodeId {
    let found = numbered(std::iter::once(root.clone())).find(|(_, other)| other == element);
    found.map_or(NodeId::ROOT, |(node, _)| node)
}

/// The numbers of the nodes in one declaration.
#[derive(Debug, Default)]
pub(crate) struct Numbers {
    nodes: UnorderedMap<SyntaxElement, NodeId>,
}

impl Numbers {
    pub(crate) fn new(roots: impl Iterator<Item = SyntaxNode>) -> Self {
        let mut nodes = UnorderedMap::default();
        for (node, element) in numbered(roots) {
            nodes.insert(element, node);
        }
        Self { nodes }
    }

    /// The number of a node or name. Anything else counts as the declaration itself.
    pub(crate) fn of(&self, element: impl Into<SyntaxElement>) -> NodeId {
        let number = self.nodes.get(&element.into());
        number.copied().unwrap_or(NodeId::ROOT)
    }
}

/// Where every node of a file is. Changes whenever the text does, so only code that shows something
/// to a person should use it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceMap {
    items: UnorderedMap<ItemId, Vec<TextRange>>,
}

impl SourceMap {
    /// Finds all nodes of `source`.
    pub fn new(source: &ast::SourceFile, file: FileId, symbols: &SymbolTable) -> Self {
        let mut items = UnorderedMap::default();
        let imports = source.imports().map(|import| import.syntax().clone());
        items.insert(imports_id(file, symbols), ranges(imports));
        for declaration in declarations(source, file, symbols) {
            let root = declaration.syntax.syntax().clone();
            items.insert(declaration.id, ranges(std::iter::once(root)));
        }
        Self { items }
    }

    /// The current position of a node of this file.
    #[must_use]
    pub fn find(&self, anchor: Anchor) -> Option<TextRange> {
        let ranges = self.items.get(&anchor.item)?;
        ranges.get(anchor.node.position()).copied()
    }
}

fn ranges(roots: impl Iterator<Item = SyntaxNode>) -> Vec<TextRange> {
    numbered(roots)
        .map(|(_, element)| trimmed(&element))
        .collect()
}

/// The range of an element without whitespace and comments around it.
fn trimmed(element: &SyntaxElement) -> TextRange {
    let SyntaxElement::Node(node) = element else {
        return element.text_range();
    };
    let mut tokens = node
        .descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .filter(|token| !token.kind().is_trivia());
    let Some(first) = tokens.next() else {
        return TextRange::empty(node.text_range().start());
    };
    let last = std::iter::successors(node.last_token(), SyntaxToken::prev_token)
        .find(|token| !token.kind().is_trivia());
    let end = last.map_or(first.text_range().end(), |last| last.text_range().end());
    TextRange::new(first.text_range().start(), end)
}
