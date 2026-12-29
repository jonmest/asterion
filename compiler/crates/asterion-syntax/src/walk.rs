//! Going through a tree without making its nodes, for steps that look at all of it.

use std::borrow::Cow;
use std::ptr;

use asterion_span::{TextRange, TextSize};
use rowan::{Children, NodeOrToken};

use crate::{SyntaxElement, SyntaxKind, SyntaxNode};

/// Tells one element of a tree from all others in it, as long as the tree is there. Making and comparing
/// it costs nothing, while each [`SyntaxElement`] takes memory of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Identity {
    /// Where its content is in the memory. Equal elements of a tree can share it.
    content: usize,
    start: TextSize,
}

impl Identity {
    /// The identity of an element.
    #[must_use]
    pub fn of(element: &SyntaxElement) -> Self {
        let content = match element {
            SyntaxElement::Node(node) => address(&*node.green()),
            SyntaxElement::Token(token) => address(token.green()),
        };
        Self {
            content,
            start: element.text_range().start(),
        }
    }
}

fn address<T>(content: &T) -> usize {
    ptr::from_ref(content).addr()
}

/// An element that a [`Walk`] comes to.
#[derive(Debug, Clone, Copy)]
pub struct Step {
    /// Which element it is.
    pub identity: Identity,
    /// Its kind.
    pub kind: SyntaxKind,
    /// Where it is, with the spaces and comments in it.
    pub range: TextRange,
    /// Whether it is a node, and not a token.
    pub is_node: bool,
}

/// All elements inside of a node, with itself, in the order of the text.
pub struct Walk<'tree> {
    first: Option<Step>,
    /// What is left of each node around the current place, the innermost one last, and where it starts.
    left: Vec<(Children<'tree>, TextSize)>,
}

impl<'tree> Walk<'tree> {
    /// Starts at `root`.
    #[must_use]
    pub fn new(root: &'tree SyntaxNode) -> Self {
        let element = root.clone().into();
        let first = Step {
            identity: Identity::of(&element),
            kind: root.kind(),
            range: root.text_range(),
            is_node: true,
        };
        let children = match root.green() {
            Cow::Borrowed(green) => vec![(green.children(), first.range.start())],
            // Only a tree that somebody changes gives a copy, and nobody changes one.
            Cow::Owned(_) => Vec::new(),
        };
        Self {
            first: Some(first),
            left: children,
        }
    }
}

impl Iterator for Walk<'_> {
    type Item = Step;

    fn next(&mut self) -> Option<Step> {
        if let Some(first) = self.first.take() {
            return Some(first);
        }
        loop {
            let (children, start) = self.left.last_mut()?;
            let Some(child) = children.next() else {
                self.left.pop();
                continue;
            };
            let from = *start;
            let (content, kind, length) = match child {
                NodeOrToken::Node(node) => (address(node), node.kind(), node.text_len()),
                NodeOrToken::Token(token) => (address(token), token.kind(), token.text_len()),
            };
            *start += length;
            if let NodeOrToken::Node(node) = child {
                self.left.push((node.children(), from));
            }
            return Some(Step {
                identity: Identity {
                    content,
                    start: from,
                },
                kind: SyntaxKind::from_number(kind.0),
                range: TextRange::at(from, length),
                is_node: matches!(child, NodeOrToken::Node(_)),
            });
        }
    }
}
