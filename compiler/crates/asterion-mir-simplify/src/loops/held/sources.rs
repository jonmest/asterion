//! Where the values of a local can come from, whichever way the function took.

use std::collections::{BTreeMap, BTreeSet};

use asterion_abi::Kind;
use asterion_mir::{
    Block, Function, FunctionId, LocalId, Statement, Static, StaticField, StaticId, Value, blocks,
};

/// What gives a local a value.
#[derive(Debug, Clone, Copy)]
pub(super) enum Source<'function> {
    /// Another local, whose value it gets.
    Local(LocalId),
    Value(&'function Value),
    /// The caller, or a stop.
    Outside,
}

/// The sources of all locals of a function.
pub(super) struct Sources<'function> {
    of: BTreeMap<LocalId, Vec<Source<'function>>>,
    statics: &'function [Static],
    blank: StaticId,
}

/// The functions whose closures a local can hold.
#[derive(Debug, Default)]
pub(super) struct Held {
    pub(super) functions: BTreeSet<FunctionId>,
    /// Whether it can hold something else, of which nothing is known.
    pub(super) has_others: bool,
}

impl<'function> Sources<'function> {
    pub(super) fn of(
        function: &'function Function,
        statics: &'function [Static],
        blank: StaticId,
    ) -> Self {
        let mut sources = Self {
            of: BTreeMap::new(),
            statics,
            blank,
        };
        for parameter in &function.parameters {
            sources.add(*parameter, Source::Outside);
        }
        sources.scan(&function.body);
        sources
    }

    fn scan(&mut self, Block(statements): &'function Block) {
        for statement in statements {
            if let Statement::Let(local, Value::Copy(from)) | Statement::Set(local, from) =
                statement
            {
                self.add(*local, Source::Local(*from));
            } else if let Statement::Let(local, value) = statement {
                self.add(*local, Source::Value(value));
            } else if let Statement::Stopped { value, signal, .. } = statement {
                self.add(*value, Source::Outside);
                self.add(*signal, Source::Outside);
            }
            for inner in blocks::inner_blocks(statement) {
                self.scan(inner);
            }
        }
    }

    fn add(&mut self, local: LocalId, source: Source<'function>) {
        self.of.entry(local).or_default().push(source);
    }

    /// What gives a local its value in the end, through all other locals. Each local that only passes it on is looked at
    /// once, so a variable that gets its own value back says nothing. A local without a source says `Outside`.
    pub(super) fn roots(&self, local: LocalId) -> Vec<(LocalId, Source<'function>)> {
        let mut roots = Vec::new();
        let mut seen = BTreeSet::from([local]);
        let mut left = vec![local];
        while let Some(local) = left.pop() {
            let Some(sources) = self.of.get(&local) else {
                roots.push((local, Source::Outside));
                continue;
            };
            for source in sources {
                let Source::Local(from) = source else {
                    roots.push((local, *source));
                    continue;
                };
                left.extend(seen.insert(*from).then_some(*from));
            }
        }
        roots
    }

    /// The functions whose closures a local can hold.
    pub(super) fn held(&self, local: LocalId) -> Held {
        let mut held = Held::default();
        for (_, source) in self.roots(local) {
            if self.is_blank(source) {
                continue;
            }
            let function = if let Source::Value(value) = source {
                self.function_of(value)
            } else {
                None
            };
            match function {
                Some(function) => {
                    held.functions.insert(function);
                }
                None => held.has_others = true,
            }
        }
        held
    }

    /// The placeholder that stands for a field of a variant that has no such field, which no way that reads the
    /// field goes by.
    pub(super) fn is_blank(&self, source: Source<'_>) -> bool {
        matches!(source, Source::Value(Value::Static(id)) if *id == self.blank)
    }

    fn function_of(&self, value: &Value) -> Option<FunctionId> {
        if let Value::Closure(function, _) = value {
            return Some(*function);
        }
        let Value::Static(StaticId(id)) = value else {
            return None;
        };
        let object = self.statics.get(usize::try_from(*id).ok()?)?;
        if let Static::Object {
            kind: Kind::Closure,
            fields,
            ..
        } = object
            && let Some(StaticField::Code(function)) = fields.first()
        {
            Some(*function)
        } else {
            None
        }
    }
}
