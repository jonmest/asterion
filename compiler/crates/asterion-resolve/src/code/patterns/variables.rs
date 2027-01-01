//! Patterns and the variables that they declare (section 4 of the expressions chapter).

use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::code::body::BodyLowering;
use crate::code::pattern_tree::{FieldPattern, Pattern, Rest, Sign};
use crate::code::tree::{Expr, Local, LocalId, Mutability, PatternId};
use crate::types;

/// The variables of the pattern that is resolved right now.
#[derive(Debug)]
pub(crate) struct Variables {
    /// Whether all of them can change. Only a single name after `let mut` can, and for other patterns
    /// the parser has reported the `mut` (EXP-05).
    mutability: Mutability,
    /// Those that were found so far.
    found: Vec<LocalId>,
    /// In the second and later alternatives of an or-pattern: those of the first one. The
    /// alternatives share their variables.
    of_first_alternative: Option<Vec<LocalId>>,
}

impl Variables {
    fn new(mutability: Mutability) -> Self {
        Self {
            mutability,
            found: Vec::new(),
            of_first_alternative: None,
        }
    }

    /// What a variable is that may have a `mut` of its own.
    fn mutability(&self, mutable: Option<&SyntaxToken>) -> Mutability {
        mutable.map_or(self.mutability, |_| Mutability::Mutable)
    }
}

impl BodyLowering<'_> {
    /// Resolves a pattern and makes its variables visible.
    pub(crate) fn pattern(&mut self, pattern: Option<&ast::Pattern>, parent: NodeId) -> PatternId {
        self.pattern_with(pattern, parent, Mutability::Fixed)
    }

    /// Resolves the pattern of a `let`, which can be `let mut`.
    pub(crate) fn pattern_with(
        &mut self,
        pattern: Option<&ast::Pattern>,
        parent: NodeId,
        mutability: Mutability,
    ) -> PatternId {
        let mut variables = Variables::new(mutability);
        let id = self.optional_pattern(pattern, parent, &mut variables);
        self.visible.extend(variables.found);
        id
    }

    /// Resolves patterns that belong together, such as the parameters of a closure.
    pub(crate) fn patterns(
        &mut self,
        patterns: impl Iterator<Item = Option<ast::Pattern>>,
        parent: NodeId,
    ) -> Vec<PatternId> {
        let mut variables = Variables::new(Mutability::Fixed);
        let ids = patterns
            .map(|pattern| self.optional_pattern(pattern.as_ref(), parent, &mut variables))
            .collect();
        self.visible.extend(variables.found);
        ids
    }

    pub(crate) fn optional_pattern(
        &mut self,
        pattern: Option<&ast::Pattern>,
        parent: NodeId,
        variables: &mut Variables,
    ) -> PatternId {
        if let Some(pattern) = pattern {
            return self.one_pattern(pattern, variables);
        }
        let error = self.base.missing(parent);
        self.add_pattern(Pattern::Error(error), parent)
    }

    fn one_pattern(&mut self, pattern: &ast::Pattern, variables: &mut Variables) -> PatternId {
        let node = self.node(pattern);
        let content = match pattern {
            ast::Pattern::WildcardPat(_) => Pattern::Wildcard,
            ast::Pattern::LiteralPat(literal) => self.literal_pattern(literal, node),
            ast::Pattern::BindPat(bind) => {
                let mutability = variables.mutability(bind.mutable().as_ref());
                let local = bind.name();
                let local = local.map(|name| self.variable(&name, mutability, variables));
                let inner = bind.pattern();
                let inner = inner.map(|inner| self.one_pattern(&inner, variables));
                match local {
                    Some(local) => Pattern::Variable(local, inner),
                    None => Pattern::Error(self.base.missing(node)),
                }
            }
            ast::Pattern::VariantPat(variant) => self.variant_pattern(variant, node, variables),
            ast::Pattern::RecordPat(record) => self.record_pattern(record, variables),
            ast::Pattern::TuplePat(tuple) => {
                let elements = tuple.elements();
                let elements: Vec<_> = elements
                    .map(|element| self.one_pattern(&element, variables))
                    .collect();
                if let [only] = elements[..] {
                    return only;
                }
                Pattern::Tuple(elements.into())
            }
            ast::Pattern::ListPat(list) => {
                let elements = list.elements();
                let elements = elements.map(|element| self.one_pattern(&element, variables));
                let elements = elements.collect();
                let rest = list.rest().map(|rest| self.rest_pattern(&rest, variables));
                Pattern::List { elements, rest }
            }
            ast::Pattern::TextPat(text) => self.text_pattern(text, node, variables),
            ast::Pattern::OrPat(or) => return self.or_pattern(or, node, variables),
        };
        // Skipped code is inside, so what is left fits more than the person meant (ARC-02).
        let content = if self.is_broken(pattern) {
            Pattern::Error(self.base.missing(node))
        } else {
            content
        };
        self.add_pattern(content, node)
    }

    /// Whether the parser skipped code inside of `pattern`.
    fn is_broken(&self, pattern: &ast::Pattern) -> bool {
        let mut inside = pattern.syntax().descendants();
        self.base.has_syntax_error() && inside.any(|node| node.kind() == SyntaxKind::Error)
    }

    /// `..` or `..rest` in a list
    pub(crate) fn rest_pattern(
        &mut self,
        rest: &ast::RestPat,
        variables: &mut Variables,
    ) -> PatternId {
        let Some(name) = rest.name() else {
            let node = self.base.node(rest.syntax().clone());
            return self.add_pattern(Pattern::Wildcard, node);
        };
        let node = self.base.node(name.clone());
        let local = self.variable(&name, variables.mutability, variables);
        self.add_pattern(Pattern::Variable(local, None), node)
    }

    fn variable(
        &mut self,
        name: &SyntaxToken,
        mutability: Mutability,
        variables: &mut Variables,
    ) -> LocalId {
        let symbol = self.base.symbol(name);
        if let Some(first) = self.called(&variables.found, symbol) {
            let message = format!(
                "this pattern already has a variable called `{}`",
                name.text()
            );
            let node = self.base.node(name.clone());
            self.base.error(SpecRule::MOD_29, node, message);
            return first;
        }
        let shared = variables.of_first_alternative.as_deref();
        let shared = shared.map(|first| self.called(first, symbol));
        if shared == Some(None) {
            let message = format!(
                "`{}` is missing in the first alternative; all of them need the same variables",
                name.text()
            );
            let node = self.base.node(name.clone());
            self.base.error(SpecRule::EXP_13, node, message);
        }
        let local = shared.flatten();
        let local = local.unwrap_or_else(|| self.declare(name, mutability));
        variables.found.push(local);
        local
    }

    fn called(&self, locals: &[LocalId], name: Symbol) -> Option<LocalId> {
        let mut locals = locals.iter().copied();
        locals.find(|local| self.locals[*local].name == name)
    }

    fn variant_pattern(
        &mut self,
        variant: &ast::VariantPat,
        node: NodeId,
        variables: &mut Variables,
    ) -> Pattern {
        let payload = variant.payload().map(|list| {
            let patterns = list.patterns();
            patterns
                .map(|pattern| self.one_pattern(&pattern, variables))
                .collect()
        });
        let Some(name) = variant.name() else {
            return Pattern::Error(self.base.missing(node));
        };
        match self.constructor(&types::words(&name)) {
            Ok(constructor) => Pattern::Constructor {
                constructor,
                payload,
            },
            Err(error) => Pattern::Error(error),
        }
    }

    fn record_pattern(&mut self, record: &ast::RecordPat, variables: &mut Variables) -> Pattern {
        let names = record.fields().filter_map(|field| field.name());
        self.base.check_unique("fields", names);
        let mut fields = Vec::new();
        for field in record.fields() {
            let Some(name) = field.name() else { continue };
            let node = self.base.node(name.clone());
            let pattern = if let Some(pattern) = field.pattern() {
                self.one_pattern(&pattern, variables)
            } else {
                let mutability = variables.mutability(field.mutable().as_ref());
                let local = self.variable(&name, mutability, variables);
                self.add_pattern(Pattern::Variable(local, None), node)
            };
            fields.push(FieldPattern {
                name: self.base.symbol(&name),
                pattern,
                node,
            });
        }
        let constructor = match record
            .name()
            .map(|name| self.constructor(&types::words(&name)))
        {
            Some(Err(error)) => return Pattern::Error(error),
            Some(Ok(constructor)) => Some(constructor),
            None => None,
        };
        Pattern::Record {
            constructor,
            fields: fields.into(),
            rest: if record.rest().is_some() {
                Rest::Ignored
            } else {
                Rest::Nothing
            },
        }
    }

    // [EXP-13]
    fn or_pattern(
        &mut self,
        or: &ast::OrPat,
        node: NodeId,
        variables: &mut Variables,
    ) -> PatternId {
        let outer = variables.of_first_alternative.take();
        let before = variables.found.len();
        let mut alternatives = Vec::new();
        let mut first: Option<Vec<LocalId>> = None;
        for alternative in or.alternatives() {
            let mut own = Variables {
                mutability: variables.mutability,
                found: Vec::new(),
                of_first_alternative: first.clone().or_else(|| outer.clone()),
            };
            alternatives.push(self.one_pattern(&alternative, &mut own));
            if let Some(first) = &first {
                self.check_alternative(first, &own.found, node);
            } else {
                for local in &own.found {
                    self.check_not_outside(variables.found.get(..before), *local);
                }
                first = Some(own.found);
            }
        }
        variables.of_first_alternative = outer;
        variables.found.extend(first.unwrap_or_default());
        if let [only] = alternatives[..] {
            return only;
        }
        self.add_pattern(Pattern::Or(alternatives.into()), node)
    }

    fn check_alternative(&mut self, first: &[LocalId], found: &[LocalId], node: NodeId) {
        for local in first {
            let name = self.locals[*local].name;
            if self.called(found, name).is_none() {
                let message = format!(
                    "`{}` is missing in one alternative; all of them need the same variables",
                    self.base.text(name)
                );
                self.base.error(SpecRule::EXP_13, node, message);
            }
        }
    }

    /// Reports a variable that the pattern around an or-pattern declares as well.
    fn check_not_outside(&mut self, outside: Option<&[LocalId]>, local: LocalId) {
        let Local { name, node, .. } = self.locals[local];
        if self.called(outside.unwrap_or_default(), name).is_some() {
            let text = self.base.text(name);
            let message = format!("this pattern already has a variable called `{text}`");
            self.base.error(SpecRule::MOD_29, node, message);
        }
    }

    fn literal_pattern(&mut self, literal: &ast::LiteralPat, node: NodeId) -> Pattern {
        let sign = if asterion_syntax::child_tokens(literal.syntax())
            .any(|token| token.kind() == SyntaxKind::Minus)
        {
            Sign::Minus
        } else {
            Sign::Plus
        };
        let value = match literal.text() {
            Some(text) => self.string(&text),
            None => self.literal_token(literal, node),
        };
        if let Expr::Literal(literal) = value {
            Pattern::Literal(sign, literal)
        } else if let Expr::Error(error) = value {
            Pattern::Error(error)
        } else {
            // The parser has reported `${ }` in a pattern.
            Pattern::Error(self.base.missing(node))
        }
    }
}
