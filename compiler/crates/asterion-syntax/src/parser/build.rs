//! Turns events into a tree and puts comments and whitespace back.

use asterion_spec::SpecRule;
use rowan::{GreenNode, GreenNodeBuilder, Language};

use super::events::Event;
use crate::lexer::Token;
use crate::{Asterion, SyntaxError, SyntaxKind, lexer};

/// How deep a tree can be. Dropping a tree takes one call for each level, and a chain such as
/// `a + a + a + ...` adds one for each operator (ARC-20).
const MAX_DEPTH: usize = 1000;

/// Builds the tree from `events`. Adds errors about the tree as a whole.
pub(super) fn build(
    events: Vec<Event>,
    text: &str,
    tokens: &[Token],
    errors: &mut Vec<SyntaxError>,
) -> GreenNode {
    let steps = resolve_parents(events);
    let mut builder = Builder {
        green: GreenNodeBuilder::new(),
        text,
        tokens,
        errors,
        depth: 0,
        unfinished_errors: 0,
    };
    for step in steps {
        match step {
            Step::Start(kind) => builder.start(kind),
            Step::Finish => builder.finish(),
            Step::Token(kind) => builder.token(kind),
        }
    }
    builder.green.finish()
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Start(SyntaxKind),
    Finish,
    Token(Option<SyntaxKind>),
}

/// Moves nodes that were started late, around ones that were already there, to their place.
fn resolve_parents(mut events: Vec<Event>) -> Vec<Step> {
    let mut steps = Vec::with_capacity(events.len());
    for index in 0..events.len() {
        match events.get(index) {
            Some(Event::Start { .. }) => {
                let first = steps.len();
                let mut next = Some(index);
                while let Some(event) = next.and_then(|index| events.get_mut(index)) {
                    let Event::Start { kind, parent } = event else {
                        break;
                    };
                    steps.extend(kind.take().map(Step::Start));
                    next = parent.take();
                }
                if let Some(chain) = steps.get_mut(first..) {
                    chain.reverse();
                }
            }
            Some(Event::Finish) => steps.push(Step::Finish),
            Some(Event::Token) => steps.push(Step::Token(None)),
            Some(Event::TokenAs(kind)) => steps.push(Step::Token(Some(*kind))),
            None => {}
        }
    }
    steps
}

struct Builder<'input> {
    green: GreenNodeBuilder<'static>,
    text: &'input str,
    /// The tokens that are not in the tree yet.
    tokens: &'input [Token],
    errors: &'input mut Vec<SyntaxError>,
    depth: usize,
    /// How many nodes beyond the limit were left out and still have to be finished.
    unfinished_errors: usize,
}

/// Nodes that doc comments can describe (LEX-05).
const DOCUMENTED: &[SyntaxKind] = &[
    SyntaxKind::Fn,
    SyntaxKind::TypeDecl,
    SyntaxKind::Trait,
    SyntaxKind::Impl,
    SyntaxKind::Effect,
    SyntaxKind::Extern,
    SyntaxKind::Const,
    SyntaxKind::Test,
    SyntaxKind::Variant,
    SyntaxKind::Field,
    SyntaxKind::AssocType,
    SyntaxKind::BuiltInType,
];

impl Builder<'_> {
    fn start(&mut self, kind: SyntaxKind) {
        if self.depth > 0 {
            // Leading comments go before the node, except for its own doc comments.
            let trivia = self.leading_trivia();
            let documentation = if DOCUMENTED.contains(&kind) || self.passes_on(kind, trivia) {
                self.documentation(trivia)
            } else {
                0
            };
            self.plain_trivia(trivia - documentation);
        }
        if self.depth == MAX_DEPTH {
            if self.unfinished_errors == 0 {
                let range = self
                    .tokens
                    .first()
                    .map(|token| token.range)
                    .unwrap_or_default();
                let message = format!(
                    "code is nested more than {MAX_DEPTH} levels deep; move the inner part into a \
                     function of its own"
                );
                self.errors
                    .push(SyntaxError::new(SpecRule::ARC_20, range, message));
            }
            self.unfinished_errors += 1;
            return;
        }
        self.green.start_node(Asterion::kind_to_raw(kind));
        self.depth += 1;
        // What is left are the doc comments of this node.
        if self.depth > 1 {
            self.add(self.leading_trivia());
        }
    }

    fn finish(&mut self) {
        if self.unfinished_errors > 0 {
            self.unfinished_errors -= 1;
            return;
        }
        if self.depth == 1 {
            self.plain_trivia(self.tokens.len());
        }
        self.green.finish_node();
        self.depth -= 1;
    }

    fn token(&mut self, kind: Option<SyntaxKind>) {
        self.plain_trivia(self.leading_trivia());
        self.add_as(1, kind);
    }

    /// How many comments and spaces come next.
    fn leading_trivia(&self) -> usize {
        self.tokens
            .iter()
            .take_while(|token| token.kind.is_trivia())
            .count()
    }

    /// How many of the next `trivia` tokens are doc comments directly before the code.
    fn documentation(&self, trivia: usize) -> usize {
        let mut count = 0;
        let before = self.tokens.get(..trivia).unwrap_or_default();
        let from_the_code_backwards = (1..).zip(before.iter().rev());
        for (index, token) in from_the_code_backwards {
            if token.kind == SyntaxKind::DocComment {
                count = index;
            } else if token.kind != SyntaxKind::Whitespace || self.line_breaks(token) > 1 {
                break;
            }
        }
        count
    }

    /// Whether an import passes on names, which a comment can be the heading of (MOD-33). `trivia`
    /// is how many comments and spaces are before it.
    fn passes_on(&self, kind: SyntaxKind, trivia: usize) -> bool {
        let first = self.tokens.get(trivia);
        let is_pub = first.is_some_and(|first| self.token_text(first) == "pub");
        kind == SyntaxKind::Import && is_pub
    }

    fn line_breaks(&self, token: &Token) -> usize {
        self.token_text(token).matches('\n').count()
    }

    /// Adds comments that belong to no declaration, so doc comments among them are misplaced.
    /// The exception is the documentation of the module.
    fn plain_trivia(&mut self, count: usize) {
        let trivia = self.tokens.get(..count).unwrap_or_default();
        let is_start = trivia
            .first()
            .is_some_and(|token| token.range.start() == 0.into());
        let module_docs = if is_start {
            self.module_documentation(trivia)
        } else {
            0
        };
        for token in trivia.iter().skip(module_docs) {
            if token.kind == SyntaxKind::DocComment {
                let message = if is_start {
                    "a doc comment goes directly before what it describes; one about the whole file \
                     has an empty line after it"
                } else {
                    "a doc comment goes directly before what it describes; use `//` here"
                };
                self.errors
                    .push(SyntaxError::new(SpecRule::LEX_05, token.range, message));
            }
        }
        self.add(count);
    }

    /// How many tokens at the start of the file belong to the documentation of the module, which
    /// ends with a blank line or the end of the file.
    fn module_documentation(&self, trivia: &[Token]) -> usize {
        let mut has_docs = false;
        for (index, token) in trivia.iter().enumerate() {
            if has_docs && token.kind == SyntaxKind::Whitespace && self.line_breaks(token) > 1 {
                return index;
            }
            has_docs |= token.kind == SyntaxKind::DocComment;
        }
        if trivia.len() == self.tokens.len() {
            trivia.len()
        } else {
            0
        }
    }

    /// Adds the next `count` tokens to the current node.
    fn add(&mut self, count: usize) {
        self.add_as(count, None);
    }

    /// Adds the next `count` tokens, with the first as `kind` if it is given.
    fn add_as(&mut self, count: usize, kind: Option<SyntaxKind>) {
        let (added, rest) = self
            .tokens
            .split_at_checked(count)
            .unwrap_or((self.tokens, &[]));
        self.tokens = rest;
        for token in added {
            let kind = kind.unwrap_or(token.kind);
            let raw = Asterion::kind_to_raw(kind);
            self.green.token(raw, lexer::slice(self.text, token.range));
        }
    }

    fn token_text(&self, token: &Token) -> &str {
        lexer::slice(self.text, token.range)
    }
}
