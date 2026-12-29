//! A sum type whose variants all hold nothing: outside of the program, a value of it is a text with
//! the name of its variant (TYP-26).

use asterion_span::ItemId;

use crate::code::pattern_tree::{Pattern, Sign};
use crate::code::tree::{Expr, ExprId, Literal, LocalId, PatternId};
use crate::derive::code::{Definition, Parts, Writer};
use crate::modules::names::Constructor;
use crate::signature::Takes;

impl Definition {
    /// The variants of a sum type, if all of them hold nothing. The one for all other names does not
    /// count (TYP-81).
    pub(in crate::derive) fn choices(&self) -> Option<&[Parts]> {
        match self {
            Self::Variants(all) if all.iter().all(Parts::is_a_name) => Some(all),
            Self::Variants(_) | Self::Record(_) => None,
        }
    }
}

impl Parts {
    /// Whether a value is only the name of the variant, or any other name.
    fn is_a_name(&self) -> bool {
        self.nodes.is_empty() || self.takes == Takes::AllOthers
    }
}

impl Writer<'_> {
    /// The name of a value: `match self { Open => "Open", Closed => "Closed" }`. For all other names,
    /// it is the one that the variant holds, if it does.
    pub(in crate::derive) fn name_of_choice(&mut self, all: &[Parts], of: LocalId) -> ExprId {
        let mut arms = Vec::new();
        for parts in all {
            let (pattern, values) = self.open(parts, "part");
            let name = values
                .first()
                .filter(|_| parts.takes == Takes::AllOthers)
                .copied();
            let name = name.unwrap_or_else(|| self.string(&self.symbols.text(parts.outside)));
            arms.push((pattern, name));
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
        let named = all.iter().filter(|parts| parts.takes == Takes::OneName);
        for parts in named {
            let text = Literal::String(parts.outside);
            let pattern = self.pattern(Pattern::Literal(Sign::Plus, text));
            arms.push((pattern, self.choice(parts)));
        }
        arms.push(self.unnamed(all, unknown, before));
        self.choose(name, arms)
    }

    /// The last case of a `match` on the name of a variant: `other => json.unknown_variant(json,
    /// other)`, or `other => Other(other)` or `_ => Other` if a variant takes all other names
    /// (TYP-80).
    pub(in crate::derive) fn unnamed(
        &mut self,
        all: &[Parts],
        unknown: ItemId,
        before: Option<LocalId>,
    ) -> (PatternId, ExprId) {
        let others = all.iter().find(|parts| parts.takes == Takes::AllOthers);
        if let Some(others) = others
            && others.nodes.is_empty()
        {
            return (self.pattern(Pattern::Wildcard), self.choice(others));
        }
        let other = self.local(self.symbols.intern("other"));
        let pattern = self.pattern(Pattern::Variable(other, None));
        let value = if let Some(others) = others {
            let holding = self.choice(others);
            let name = self.read(other);
            self.apply(holding, &[name], self.node)
        } else {
            let values = before.into_iter().chain([other]);
            let values: Vec<_> = values.map(|value| self.read(value)).collect();
            self.call_function(unknown, &values)
        };
        (pattern, value)
    }

    /// The value of a variant that holds nothing: `Open`, or `Open {}`. For one that holds something
    /// without a name, it is what makes the value.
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
