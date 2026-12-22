//! A sum type whose variants all hold nothing: outside of the program, a value of it is a text with
//! the name of its variant (TYP-26).

use asterion_span::ItemId;

use crate::code::pattern_tree::{Pattern, Sign};
use crate::code::tree::{Expr, ExprId, Literal, LocalId};
use crate::derive::code::{Definition, Parts, Writer};
use crate::modules::names::Constructor;

impl Definition {
    /// The variants of a sum type, if all of them hold nothing.
    pub(in crate::derive) fn choices(&self) -> Option<&[Parts]> {
        match self {
            Self::Variants(all) if all.iter().all(|parts| parts.nodes.is_empty()) => Some(all),
            Self::Variants(_) | Self::Record(_) => None,
        }
    }
}

impl Writer<'_> {
    /// The name of a value: `match self { Open => "Open", Closed => "Closed" }`
    pub(in crate::derive) fn name_of_choice(&mut self, all: &[Parts], of: LocalId) -> ExprId {
        let mut arms = Vec::new();
        for parts in all {
            let (pattern, _) = self.open(parts, "part");
            arms.push((pattern, self.string(&self.symbols.text(parts.variant))));
        }
        let value = self.read(of);
        self.choose(value, arms)
    }

    /// The value with the name that `name` gives:
    /// `match name { "Open" => Open, "Closed" => Closed, other => json.unknown_variant(json, other) }`,
    /// where `unknown` is the function in the last case, and `before` what it gets first.
    pub(in crate::derive) fn choice_named(
        &mut self,
        all: &[Parts],
        name: ExprId,
        unknown: ItemId,
        before: Option<LocalId>,
    ) -> ExprId {
        let mut arms = Vec::new();
        for parts in all {
            let text = Literal::String(parts.variant);
            let pattern = self.pattern(Pattern::Literal(Sign::Plus, text));
            arms.push((pattern, self.choice(parts)));
        }
        let other = self.local(self.symbols.intern("other"));
        let pattern = self.pattern(Pattern::Variable(other, None));
        let values = before.into_iter().chain([other]);
        let values: Vec<_> = values.map(|value| self.read(value)).collect();
        arms.push((pattern, self.call_function(unknown, &values)));
        self.choose(name, arms)
    }

    /// The value of a variant that holds nothing: `Open`, or `Open {}`.
    fn choice(&mut self, parts: &Parts) -> ExprId {
        let constructor = Constructor::Variant {
            of: self.ty,
            name: parts.variant,
        };
        let value = match &parts.labels {
            Some(_) => Expr::Record {
                constructor,
                fields: Box::default(),
            },
            None => Expr::Constructor(constructor),
        };
        self.add(value, self.node)
    }
}
