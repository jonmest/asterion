//! What the generated accessors have in common.

use std::marker::PhantomData;

use super::AstNode;
use crate::{Asterion, SyntaxKind, SyntaxNode, SyntaxToken};

/// The children of a node that have type `N`.
#[derive(Debug, Clone)]
pub struct Children<N> {
    nodes: rowan::SyntaxNodeChildren<Asterion>,
    kind: PhantomData<N>,
}

impl<N: AstNode> Iterator for Children<N> {
    type Item = N;

    fn next(&mut self) -> Option<N> {
        self.nodes.find_map(N::cast)
    }
}

pub(super) fn children<N: AstNode>(parent: &SyntaxNode) -> Children<N> {
    Children {
        nodes: parent.children(),
        kind: PhantomData,
    }
}

/// The child of type `N` after `skip` others.
pub(super) fn child<N: AstNode>(parent: &SyntaxNode, skip: usize) -> Option<N> {
    children(parent).nth(skip)
}

/// The same, but without looking at the first nodes of the parent.
pub(super) fn child_after<N: AstNode>(
    parent: &SyntaxNode,
    before: usize,
    skip: usize,
) -> Option<N> {
    let nodes = parent.children().skip(before);
    nodes.filter_map(N::cast).nth(skip)
}

/// The first child of type `N` behind the first one of type `B`.
pub(super) fn child_behind<B: AstNode, N: AstNode>(parent: &SyntaxNode) -> Option<N> {
    let nodes = parent.children();
    let mut nodes = nodes.skip_while(|node| B::cast(node.clone()).is_none());
    nodes.next()?;
    nodes.find_map(N::cast)
}

pub(super) fn tokens(
    parent: &SyntaxNode,
    kind: SyntaxKind,
) -> impl Iterator<Item = SyntaxToken> + use<> {
    let children = parent.children_with_tokens();
    children.filter_map(move |child| child.into_token().filter(|token| token.kind() == kind))
}

pub(super) fn token(parent: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxToken> {
    tokens(parent, kind).next()
}
