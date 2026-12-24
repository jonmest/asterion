//! The numbers of the nodes in a declaration, and their places in the text.
//!
//! Nodes and names are numbered in the order of the text. Whitespace and comments have no number, so
//! changing them changes no number either.

use std::iter;

use asterion_span::{Anchor, FileId, ItemId, NodeId, SymbolTable, TextRange, UnorderedMap};
use asterion_syntax::ast::{self, AstNode, Item};
use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, WalkEvent};

use super::{Declaration, Parent, declarations, imports_id};

/// What of a declaration has to be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Read {
    /// All of it.
    Everything,
    /// All but the code of functions, which is most of it. The numbers of the rest are the same.
    WithoutCode,
}

/// A part of a declaration whose nodes have numbers, in the order of the numbers.
struct Root {
    node: SyntaxNode,
    /// The code in it that comes later, as a root of its own.
    without: Option<TextRange>,
}

impl Declaration {
    /// The parts of the declaration that have numbers. A function of an implementation can also
    /// mention the type parameters and the type of the implementation. Those come before the code of
    /// the function, so that editing the code does not change their numbers (PAT-02).
    fn roots(&self) -> Vec<Root> {
        let whole = |node| Root {
            node,
            without: None,
        };
        let own = self.syntax.syntax().clone();
        let (Item::Fn(function), Parent::Impl(_, parent)) = (&self.syntax, &self.parent) else {
            return vec![whole(own)];
        };
        let generics = parent.generics().map(|generics| generics.syntax().clone());
        let target = parent.target().map(|target| target.syntax().clone());
        let body = function.body().map(|body| body.syntax().clone());
        let own = Root {
            node: own,
            without: body.as_ref().map(SyntaxNode::text_range),
        };
        let others = generics.into_iter().chain(target).chain(body);
        iter::once(own).chain(others.map(whole)).collect()
    }

    /// The numbers of its nodes.
    pub(crate) fn numbers(&self, read: Read) -> Numbers {
        let mut numbers = Numbers::default();
        let mut next = Some(NodeId::ROOT);
        for root in self.roots() {
            next = numbers.add(&root, read, next);
        }
        numbers
    }

    /// The places of its nodes in the file, by their numbers.
    #[must_use]
    pub fn places(&self) -> Vec<TextRange> {
        let elements = self.roots().into_iter().flat_map(|root| {
            let elements = root.node.descendants_with_tokens();
            elements.filter(move |element| !root.leaves_out(element))
        });
        let ranges = numbered(elements).map(|(_, element)| trimmed(&element));
        match &self.origin {
            Some(origin) => ranges.map(|range| origin.source_of(range)).collect(),
            None => ranges.collect(),
        }
    }
}

impl Root {
    fn leaves_out(&self, element: &SyntaxElement) -> bool {
        let range = element.text_range();
        self.without.is_some_and(|code| code.contains_range(range))
    }
}

/// Whether a node or token has a number: all nodes and names do.
fn has_number(element: &SyntaxElement) -> bool {
    match element {
        SyntaxElement::Node(_) => true,
        SyntaxElement::Token(token) => is_name(token.kind()),
    }
}

fn is_name(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::LowerIdent | SyntaxKind::UpperIdent | SyntaxKind::SelfTypeKw
    )
}

/// Those of the elements that have a number.
fn numbered(
    elements: impl Iterator<Item = SyntaxElement>,
) -> impl Iterator<Item = (NodeId, SyntaxElement)> {
    let numbers = iter::successors(Some(NodeId::ROOT), |node| node.next());
    numbers.zip(elements.filter(has_number))
}

/// The number of one element of a declaration. Reads the declaration only up to there.
pub(crate) fn number_in(root: &SyntaxNode, element: &SyntaxElement) -> NodeId {
    let found = numbered(root.descendants_with_tokens()).find(|(_, other)| other == element);
    found.map_or(NodeId::ROOT, |(node, _)| node)
}

/// The numbers of the nodes in one declaration.
#[derive(Debug, Default)]
pub(crate) struct Numbers {
    nodes: UnorderedMap<SyntaxElement, NodeId>,
}

impl Numbers {
    pub(crate) fn new(elements: impl Iterator<Item = SyntaxElement>) -> Self {
        let mut nodes = UnorderedMap::default();
        for (node, element) in numbered(elements) {
            nodes.insert(element, node);
        }
        Self { nodes }
    }

    /// Adds the nodes of `root`, the first one with the number `next`. Returns the number that comes
    /// after them.
    fn add(&mut self, root: &Root, read: Read, mut next: Option<NodeId>) -> Option<NodeId> {
        let mut steps = root.node.preorder_with_tokens();
        while let Some(step) = steps.next() {
            let WalkEvent::Enter(element) = step else {
                continue;
            };
            if root.leaves_out(&element) {
                steps.skip_subtree();
                continue;
            }
            if !has_number(&element) {
                continue;
            }
            let number = next?;
            next = number.next();
            if let SyntaxElement::Node(node) = &element
                && node.kind() == SyntaxKind::Block
                && read == Read::WithoutCode
            {
                let inside = asterion_syntax::count_inside(node, is_name);
                next = number.after(inside.saturating_add(1));
                steps.skip_subtree();
            }
            self.nodes.insert(element, number);
        }
        next
    }

    /// The number of a node or name. Anything else counts as the declaration itself.
    pub(crate) fn of(&self, element: impl Into<SyntaxElement>) -> NodeId {
        let number = self.nodes.get(&element.into());
        number.copied().unwrap_or(NodeId::ROOT)
    }
}

/// Where every node of a file is, for whoever does not keep the syntax. Changes whenever the text does,
/// so only code that shows something to a person should use it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceMap {
    items: UnorderedMap<ItemId, Vec<TextRange>>,
}

impl SourceMap {
    /// Finds all nodes of `source`.
    pub fn new(source: &ast::SourceFile, file: FileId, symbols: &SymbolTable) -> Self {
        let mut items = UnorderedMap::default();
        items.insert(imports_id(file, symbols), places_of_imports(source));
        for declaration in declarations(source, file, symbols) {
            items.insert(declaration.id, declaration.places());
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

/// The places of the nodes in the imports of a file, by their numbers.
#[must_use]
pub fn places_of_imports(source: &ast::SourceFile) -> Vec<TextRange> {
    let imports = source.imports();
    let elements = imports.flat_map(|import| import.syntax().descendants_with_tokens());
    let places = numbered(elements).map(|(_, element)| trimmed(&element));
    places.collect()
}

/// The range of an element without whitespace and comments around it.
fn trimmed(element: &SyntaxElement) -> TextRange {
    let SyntaxElement::Node(node) = element else {
        return element.text_range();
    };
    let mut tokens =
        asterion_syntax::descendant_tokens(node).filter(|token| !token.kind().is_trivia());
    let Some(first) = tokens.next() else {
        return TextRange::empty(node.text_range().start());
    };
    let last = iter::successors(node.last_token(), SyntaxToken::prev_token)
        .find(|token| !token.kind().is_trivia());
    let end = last.map_or(first.text_range().end(), |last| last.text_range().end());
    TextRange::new(first.text_range().start(), end)
}

#[cfg(test)]
mod tests {
    use asterion_span::{SourceFiles, SymbolTable};
    use asterion_syntax::ast::{AstNode, SourceFile};

    use super::{Read, declarations, numbered};

    const TEXT: &str = r"
trait Shape {
  fn area(self) -> f64 { self.width() * self.width() }
  type Unit
  fn width(self) -> f64
}

impl[T: Shape] Shape for Box[T] {
  type Unit = T
  fn area(self) -> f64 { let a = self.width() a * a }
  fn width(self) -> f64 { 1.0 }
}

fn twice[T](value: T, by: fn(T) -> T) -> T { by(by(value)) }
";

    // [PAT-01]
    #[test]
    fn what_is_read_without_code_has_the_same_numbers() {
        let (symbols, mut files) = (SymbolTable::default(), SourceFiles::default());
        let file = files.add("main.ast", TEXT);
        let source = SourceFile::cast(asterion_syntax::parse(TEXT).syntax()).unwrap();
        let mut left_out = Vec::new();
        for declaration in declarations(&source, file, &symbols) {
            let all = declaration.numbers(Read::Everything);
            let outside = declaration.numbers(Read::WithoutCode);
            let elements = declaration.roots().into_iter();
            let elements = elements.flat_map(|root| root.node.descendants_with_tokens());
            let mut count = 0;
            for (_, element) in numbered(elements) {
                if let Some(number) = outside.nodes.get(&element) {
                    assert_eq!(all.nodes.get(&element), Some(number), "{element:?}");
                    count += 1;
                }
            }
            assert!(count > 0);
            left_out.push(outside.nodes.len() < all.nodes.len());
        }
        // The function of the trait without code is the only one from which nothing is left out.
        assert_eq!(left_out, [true, true, false, true, true, true, true]);
    }
}
