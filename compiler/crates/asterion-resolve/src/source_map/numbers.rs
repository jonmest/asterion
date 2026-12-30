//! The numbers of the nodes in a declaration, and their places in the text.
//!
//! Nodes and names are numbered in the order of the text. Whitespace and comments have no number, so
//! changing them changes no number either.

use std::iter;

use asterion_span::{
    Anchor, FileId, ItemId, NodeId, SymbolTable, TextRange, TextSize, UnorderedMap,
};
use asterion_syntax::ast::{self, AstNode, Item};
use asterion_syntax::{Identity, Step, SyntaxElement, SyntaxKind, SyntaxNode, Walk};

use super::{Declaration, Parent, imports_id};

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
        let roots = self.roots();
        let places = roots.iter().flat_map(Root::places);
        match &self.origin {
            Some(origin) => places.map(|range| origin.source_of(range)).collect(),
            None => places.collect(),
        }
    }
}

impl Root {
    fn leaves_out(&self, step: &Step) -> bool {
        let without = self.without;
        without.is_some_and(|code| code.contains_range(step.range))
    }

    fn places(&self) -> Vec<TextRange> {
        let all: Vec<Step> = Walk::new(&self.node).collect();
        let tokens = all.iter().filter(|step| !step.is_node);
        let tokens = tokens.filter(|token| !token.kind.is_trivia());
        let tokens: Vec<TextRange> = tokens.map(|token| token.range).collect();
        let numbered = all.iter().filter(|step| has_number(step));
        let numbered = numbered.filter(|step| !self.leaves_out(step));
        numbered.map(|step| trimmed(step, &tokens)).collect()
    }
}

/// Whether a node or token has a number: all nodes and names do.
fn has_number(step: &Step) -> bool {
    let is_name = matches!(
        step.kind,
        SyntaxKind::LowerIdent | SyntaxKind::UpperIdent | SyntaxKind::SelfTypeKw
    );
    step.is_node || is_name
}

/// The number of one element of a declaration. Reads the declaration only up to there.
pub(crate) fn number_in(root: &SyntaxNode, element: &SyntaxElement) -> NodeId {
    let wanted = Identity::of(element);
    let mut numbered = Walk::new(root).filter(has_number);
    let position = numbered.position(|step| step.identity == wanted);
    let number = position.and_then(|position| NodeId::ROOT.after(position));
    number.unwrap_or(NodeId::ROOT)
}

/// The numbers of the nodes in one declaration, which has to be there as long as this is.
#[derive(Debug, Default)]
pub(crate) struct Numbers {
    nodes: UnorderedMap<Identity, NodeId>,
}

impl Numbers {
    /// The numbers of the nodes in several declarations after each other.
    pub(crate) fn of_all<'tree>(nodes: impl Iterator<Item = &'tree SyntaxNode>) -> Self {
        let mut numbers = Self::default();
        let mut next = Some(NodeId::ROOT);
        for node in nodes {
            let root = Root {
                node: node.clone(),
                without: None,
            };
            next = numbers.add(&root, Read::Everything, next);
        }
        numbers
    }

    /// Adds the nodes of `root`, the first one with the number `next`. Returns the number that comes
    /// after them.
    fn add(&mut self, root: &Root, read: Read, mut next: Option<NodeId>) -> Option<NodeId> {
        // The end of the code whose nodes get no entry.
        let mut unread = TextSize::default();
        for step in Walk::new(&root.node) {
            if !has_number(&step) || root.leaves_out(&step) {
                continue;
            }
            let number = next?;
            next = number.next();
            if step.range.start() < unread {
                continue;
            }
            if step.kind == SyntaxKind::Block && read == Read::WithoutCode {
                unread = step.range.end();
            }
            self.nodes.insert(step.identity, number);
        }
        next
    }

    /// The number of a node or name. Anything else counts as the declaration itself.
    pub(crate) fn of(&self, element: impl Into<SyntaxElement>) -> NodeId {
        let number = self.nodes.get(&Identity::of(&element.into()));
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
    /// Finds all nodes of `source`, whose declarations are `declared`.
    pub fn new(
        source: &ast::SourceFile,
        declared: &[Declaration],
        file: FileId,
        symbols: &SymbolTable,
    ) -> Self {
        let mut items = UnorderedMap::default();
        items.insert(imports_id(file, symbols), places_of_imports(source));
        for declaration in declared {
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
    let imports = source.imports().map(|import| Root {
        node: import.syntax().clone(),
        without: None,
    });
    imports.flat_map(|import| import.places()).collect()
}

/// The range of an element without whitespace and comments around it. `tokens` are the places of the
/// other tokens around it, in the order of the text.
fn trimmed(step: &Step, tokens: &[TextRange]) -> TextRange {
    if !step.is_node {
        return step.range;
    }
    let (start, end) = (step.range.start(), step.range.end());
    let first = tokens.partition_point(|token| token.start() < start);
    let after = tokens.partition_point(|token| token.end() <= end);
    match tokens.get(first..after) {
        Some([only]) => *only,
        Some([first, .., last]) => TextRange::new(first.start(), last.end()),
        Some([]) | None => TextRange::empty(start),
    }
}

#[cfg(test)]
mod tests {
    use asterion_span::{SourceFiles, SymbolTable};
    use asterion_syntax::ast::{AstNode, SourceFile};

    use super::{Read, Walk};
    use crate::source_map::declarations;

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
            let roots = declaration.roots();
            let steps = roots.iter().flat_map(|root| Walk::new(&root.node));
            let mut count = 0;
            for step in steps {
                if let Some(number) = outside.nodes.get(&step.identity) {
                    assert_eq!(all.nodes.get(&step.identity), Some(number), "{step:?}");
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
