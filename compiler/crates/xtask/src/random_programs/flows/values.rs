//! Expressions. Numbers stay below 1009 and collections short, so that only a few programs panic.

use super::parts::{Scope, Signature, Tasks, Type, Writer};

impl Writer {
    /// An expression of the type.
    pub(super) fn value(&mut self, scope: &Scope, ty: Type, depth: u32) -> String {
        if self.once_in(3)
            && let Some(name) = scope.pick(self, ty)
        {
            return name;
        }
        if depth == 0 {
            return self.leaf(scope, ty);
        }
        if let Some(shared) = self.any_type(scope, ty, depth) {
            return format!("({shared})");
        }
        match ty {
            Type::Int => self.int(scope, depth),
            Type::Text => self.text(scope, depth),
            Type::Ints => self.ints(scope, depth),
            Type::Crates => self.crates(scope, depth),
            Type::Crate => self.crate_value(scope, depth),
            Type::Tree => self.tree(scope, depth),
            Type::Maybe => self.maybe(scope, depth),
            Type::Pair => self.pair(scope, depth),
            Type::Table => self.table(scope, depth),
            Type::Own => self.own(scope, depth),
        }
    }

    /// The simplest value: a variable, or one without parts that do something.
    fn leaf(&mut self, scope: &Scope, ty: Type) -> String {
        if let Some(name) = scope.pick(self, ty) {
            return name;
        }
        let number = self.number();
        match ty {
            Type::Int => number,
            Type::Text => format!("\"{}\"", self.word()),
            Type::Ints => format!("[{number}, {}]", self.number()),
            Type::Crates => format!("[{}]", self.leaf(&Scope::empty(), Type::Crate)),
            Type::Crate => format!(
                "Crate {{ n: {number}, name: \"{}\", items: [{}], pair: ({}, \"\") }}",
                self.word(),
                self.number(),
                self.number()
            ),
            Type::Tree => "Tree.Leaf".to_owned(),
            Type::Maybe => format!("Some({number})"),
            Type::Pair => format!("({number}, \"{}\")", self.word()),
            Type::Table => format!("Map.from_array([({number}, [{}])])", self.number()),
            Type::Own => "own".to_owned(),
        }
    }

    /// The ways to a value that every type has.
    fn any_type(&mut self, scope: &Scope, ty: Type, depth: u32) -> Option<String> {
        let less = depth - 1;
        Some(match self.below(28) {
            0 => {
                let condition = self.condition(scope, less);
                let yes = self.value(scope, ty, less);
                let no = self.value(scope, ty, less);
                format!("(if ({condition}) {{ {yes} }} else {{ {no} }})")
            }
            1 => {
                let mut inner = scope.clone();
                let statements = self.statements(&mut inner, 2);
                let last = self.value(&inner, ty, less);
                format!("{{\n{statements}{last}\n}}")
            }
            2 => {
                let kept = self.value(scope, ty, less);
                let number = self.value(scope, Type::Int, less);
                format!("Ask.keep({kept}, {number})")
            }
            3 => {
                let count = self.below(4);
                let start = self.value(scope, ty, less);
                let mut inner = scope.closed();
                inner.fails = false;
                inner.loops += 1;
                let (round, now) = (self.fresh(), self.fresh());
                inner.add(&round, Type::Int);
                inner.add(&now, ty);
                let statements = self.statements(&mut inner, 2);
                let last = self.value(&inner, ty, less);
                format!(
                    "times({count}, {start}, fn({round}, {now}) {{\nlet _ = ({round}, {now})\n{statements}{last}\n}})"
                )
            }
            4 | 5 => return self.earlier(scope, ty),
            6 if self.tasks == Tasks::Never || ty != Type::Own => self.handled(scope, ty, less),
            7 => {
                let maybe = self.value(scope, Type::Maybe, less);
                let name = self.fresh();
                let mut inner = scope.clone();
                inner.add(&name, Type::Int);
                let guard = self.condition(&inner, less);
                let some = self.value(&inner, ty, less);
                let other = self.value(&inner, ty, less);
                let none = self.value(scope, ty, less);
                format!(
                    "match ({maybe}) {{\nSome({name}) if ({guard}) => {some}\nSome({name}) => {{\nlet _ = {name}\n{other}\n}}\nNone => {none}\n}}"
                )
            }
            8 => {
                let tree = self.value(scope, Type::Tree, less);
                self.by_tree(scope, ty, &tree, less)
            }
            9 | 10 => return self.by_shelf(scope, ty, less),
            11 | 12 => return self.by_stream(scope, ty, less),
            _ => return None,
        })
    }

    fn by_tree(&mut self, scope: &Scope, ty: Type, tree: &str, depth: u32) -> String {
        let (left, number, right) = (self.fresh(), self.fresh(), self.fresh());
        let mut fork = scope.clone();
        fork.add(&left, Type::Tree);
        fork.add(&number, Type::Int);
        fork.add(&right, Type::Tree);
        let in_fork = self.value(&fork, ty, depth);
        let (found, items) = (self.fresh(), self.fresh());
        let mut named = scope.clone();
        named.add(&found, Type::Crate);
        let in_named = self.value(&named, ty, depth);
        let mut inside = scope.clone();
        inside.add(&items, Type::Ints);
        let in_items = self.value(&inside, ty, depth);
        let last = self.value(scope, ty, depth);
        let fixed = self.below(5);
        format!(
            "match ({tree}) {{\n\
             Named {{ crate: Crate {{ n: {fixed}, items: {items}, .. }}, .. }} => {{\nlet _ = {items}\n{in_items}\n}}\n\
             Fork({left}, {number}, {right}) => {{\nlet _ = ({left}, {number}, {right})\n{in_fork}\n}}\n\
             Named {{ crate: {found}, next: Some(_) }} => {{\nlet _ = {found}\n{in_named}\n}}\n\
             Named {{ .. }} | Leaf => {last}\n}}"
        )
    }

    /// A call of a function that was written before.
    fn earlier(&mut self, scope: &Scope, ty: Type) -> Option<String> {
        if !scope.fails || scope.loops > 1 {
            return None;
        }
        let fitting: Vec<Signature> = self
            .functions
            .iter()
            .filter(|function| {
                function.result == ty || function.result == Type::Own && ty.is_weighed()
            })
            .cloned()
            .collect();
        let at = self.below(fitting.len());
        let function = fitting.get(at)?.clone();
        let rounds = self.below(3).to_string();
        let own = (function.result == Type::Own).then_some(ty);
        Some(self.call(scope, &function, &rounds, own))
    }

    /// A call that passes failures on. `rounds` is for a function that calls itself, and `own` is
    /// what its type parameter stands for, if that matters.
    pub(super) fn call(
        &mut self,
        scope: &Scope,
        function: &Signature,
        rounds: &str,
        own: Option<Type>,
    ) -> String {
        let own = own.unwrap_or_else(|| Type::weighed(self));
        let mut arguments = Vec::new();
        for (at, ty) in function.parameters.iter().enumerate() {
            let ty = if *ty == Type::Own { &own } else { ty };
            arguments.push(if at == 0 && function.calls_itself {
                rounds.to_owned()
            } else {
                self.value(scope, *ty, 1)
            });
        }
        format!("{}({})?", function.name, arguments.join(", "))
    }

    /// A `Bool`.
    pub(super) fn condition(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth.saturating_sub(1);
        match self.below(9) {
            0 | 1 => {
                let one = self.value(scope, Type::Int, less);
                let other = self.value(scope, Type::Int, less);
                format!("{one} < {other}")
            }
            2 | 3 => {
                let one = self.value(scope, Type::Int, less);
                format!("{one} % 3 == {}", self.below(3))
            }
            4 if depth > 0 => {
                let one = self.condition(scope, less);
                let other = self.condition(scope, less);
                let sign = if self.once_in(2) { "&&" } else { "||" };
                format!("({one} {sign} {other})")
            }
            5 if depth > 0 => format!("!({})", self.condition(scope, less)),
            6 => {
                let items = self.value(scope, Type::Ints, less);
                let one = self.value(scope, Type::Int, less);
                format!("({items}).contains({one})")
            }
            _ => {
                let ty = Type::any(self);
                let one = self.value(scope, ty, less);
                let other = self.value(scope, ty, less);
                let ordered = !matches!(ty, Type::Table | Type::Pair | Type::Maybe);
                let sign = match self.below(3) {
                    0 if ordered => "<",
                    1 if ordered => ">=",
                    _ => "==",
                };
                format!("({one}) {sign} ({other})")
            }
        }
    }

    fn int(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth - 1;
        match self.below(17) {
            0 | 1 => {
                let one = self.value(scope, Type::Int, less);
                let other = self.value(scope, Type::Int, less);
                let sign = ["+", "-", "*"].get(self.below(3)).copied().unwrap_or("+");
                format!("(({one}) {sign} ({other})) % 1009")
            }
            2 | 3 => format!("Ask.ask({})", self.value(scope, Type::Int, less)),
            4 => format!("({}).len().to_i32()", self.value(scope, Type::Ints, less)),
            5 => {
                let items = self.value(scope, Type::Ints, less);
                let start = self.value(scope, Type::Int, less);
                format!("({items}).fold({start}, fn(sum, x) (sum * 3 + x) % 1009)")
            }
            6 => {
                let items = self.value(scope, Type::Ints, less);
                let other = self.value(scope, Type::Int, less);
                format!("({items}).get({}).unwrap_or({other})", self.below(4))
            }
            7 => format!("({}).weight()", self.value(scope, Type::Tree, less)),
            8 => format!("({}).twice()", self.value(scope, Type::Crates, less)),
            9 => {
                let one = self.value(scope, Type::Crate, less);
                let field = ["n", "pair.0", "weight()"]
                    .get(self.below(3))
                    .copied()
                    .unwrap_or("n");
                format!("({one}).{field}")
            }
            10 => format!("({}).0", self.value(scope, Type::Pair, less)),
            15 => {
                let rounds = self.value(scope, Type::Int, less);
                let one = self.value(scope, Type::Crate, less);
                format!("by_names({rounds}, {one})")
            }
            16 => {
                let ty = [Type::Ints, Type::Crates].get(self.below(2)).copied();
                let items = self.value(scope, ty.unwrap_or(Type::Ints), less);
                format!("reports({items}, {})", self.value(scope, Type::Int, less))
            }
            11 => format!(
                "({}).char_len().to_i32()",
                self.value(scope, Type::Text, less)
            ),
            12 if self.own_allowed() => {
                format!("({}).twice()", self.value(scope, Type::Own, less))
            }
            12 if self.once_in(4) => {
                let items = self.value(scope, Type::Ints, less);
                format!("({items})[{}]", self.below(3))
            }
            13 if self.once_in(4) => {
                let one = self.value(scope, Type::Int, less);
                let other = self.value(scope, Type::Int, less);
                format!("({one}) / (({other}) % 7)")
            }
            _ => self.leaf(scope, Type::Int),
        }
    }

    fn text(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth - 1;
        match self.below(8) {
            0 | 1 => {
                let one = self.value(scope, Type::Int, less);
                let other = self.value(scope, Type::Text, less);
                format!("\"${{{one}}}-${{{other}}}\"")
            }
            2 | 3 => {
                let one = self.value(scope, Type::Int, less);
                let mut inner = scope.closed();
                inner.fails = false;
                let other = self.value(&inner, Type::Text, less);
                if scope.fails && self.once_in(2) {
                    format!("Ask.find({one})?")
                } else {
                    format!("Ask.find({one}).unwrap_or_else(fn(_) {other})")
                }
            }
            4 => format!("({}).name", self.value(scope, Type::Crate, less)),
            5 => format!("({}).1", self.value(scope, Type::Pair, less)),
            6 => {
                let one = self.value(scope, Type::Int, less);
                let name = self.fresh();
                format!(
                    "match Ask.find({one}) {{\nOk({name}) => {name}\nErr({name}) => \"${{{name}}}!\"\n}}"
                )
            }
            _ => {
                let ty = Type::any(self);
                format!("({}).debug().take(30)", self.value(scope, ty, less))
            }
        }
    }

    fn ints(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth - 1;
        let mut inner = scope.closed();
        let name = self.fresh();
        inner.add(&name, Type::Int);
        inner.loops += 1;
        inner.fails = false;
        let items = self.value(scope, Type::Ints, less);
        match self.below(9) {
            0 | 1 => format!("({items}).push({})", self.value(scope, Type::Int, less)),
            2 => {
                let change = self.value(&inner, Type::Int, less);
                format!("({items}).map(fn({name}) {{\nlet _ = {name}\n{change}\n}})")
            }
            3 => {
                let condition = self.condition(&inner, less);
                format!("({items}).filter(fn({name}) {{\nlet _ = {name}\n{condition}\n}})")
            }
            4 => format!("({items}).sort()"),
            5 => format!("({items}).reverse()"),
            6 => format!("({}).items", self.value(scope, Type::Crate, less)),
            7 => {
                let table = self.value(scope, Type::Table, less);
                let key = self.value(scope, Type::Int, less);
                format!("({table}).get({key}).unwrap_or({items})")
            }
            _ => format!(
                "[{}, {}]",
                self.value(scope, Type::Int, less),
                self.number()
            ),
        }
    }

    fn crates(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth - 1;
        let all = self.value(scope, Type::Crates, less);
        match self.below(6) {
            0 | 1 => format!(
                "({all}).push({}).take(5)",
                self.value(scope, Type::Crate, less)
            ),
            2 => format!("({all}).sort()"),
            3 => {
                let name = self.fresh();
                let mut inner = scope.closed();
                inner.fails = false;
                inner.loops += 1;
                inner.add(&name, Type::Crate);
                let number = self.value(&inner, Type::Int, less);
                format!("({all}).map(fn({name}) {{ ..{name}, n: {number} }})")
            }
            _ => {
                let one = self.value(scope, Type::Crate, less);
                format!("[{one}, {}]", self.value(scope, Type::Crate, less))
            }
        }
    }

    fn crate_value(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth - 1;
        match self.below(5) {
            0 => {
                let old = self.fresh();
                let one = self.value(scope, Type::Crate, less);
                let items = self.value(scope, Type::Ints, less);
                let number = self.value(scope, Type::Int, less);
                format!("{{\nlet {old} = {one}\n{{ ..{old}, items: {items}, n: {number} }}\n}}")
            }
            1 => {
                let all = self.value(scope, Type::Crates, less);
                let other = self.value(scope, Type::Crate, less);
                format!("({all}).last().unwrap_or({other})")
            }
            _ => {
                let number = self.value(scope, Type::Int, less);
                let name = self.value(scope, Type::Text, less);
                let items = self.value(scope, Type::Ints, less);
                let pair = self.value(scope, Type::Pair, less);
                format!("Crate {{ n: {number}, name: {name}, items: {items}, pair: {pair} }}")
            }
        }
    }

    fn tree(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth - 1;
        match self.below(4) {
            0 => "Tree.Leaf".to_owned(),
            1 | 2 => {
                let left = self.value(scope, Type::Tree, less);
                let number = self.value(scope, Type::Int, less);
                let right = self.value(scope, Type::Tree, less);
                format!("Fork({left}, {number}, {right})")
            }
            _ => {
                let one = self.value(scope, Type::Crate, less);
                let next = self.value(scope, Type::Maybe, less);
                format!("Named {{ crate: {one}, next: {next} }}")
            }
        }
    }

    fn maybe(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth - 1;
        match self.below(5) {
            0 => "(if true { None } else { Some(1) })".to_owned(),
            1 => format!("({}).first()", self.value(scope, Type::Ints, less)),
            2 => {
                let maybe = self.value(scope, Type::Maybe, less);
                let name = self.fresh();
                let mut inner = scope.closed();
                inner.fails = false;
                inner.add(&name, Type::Int);
                let change = self.value(&inner, Type::Int, less);
                format!("({maybe}).map(fn({name}) {{\nlet _ = {name}\n{change}\n}})")
            }
            3 => {
                let items = self.value(scope, Type::Ints, less);
                format!("({items}).find(fn(x) x % 2 == {})", self.below(2))
            }
            _ => format!("Some({})", self.value(scope, Type::Int, less)),
        }
    }

    /// Something of the type parameter, of which nothing is known but its bounds.
    fn own(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth - 1;
        let one = self.value(scope, Type::Own, less);
        let other = self.value(scope, Type::Own, less);
        match self.below(5) {
            0 => format!("({one}).max({other})"),
            1 => format!("[{one}, {other}].sort()[{}]", self.below(2)),
            2 => format!("(if {one}.twice() > {other}.weight() {{ {one} }} else {{ {other} }})"),
            3 => {
                let mut inner = scope.closed();
                inner.fails = false;
                let least = self.value(&inner, Type::Own, less);
                format!(
                    "times({}, {one}, fn(_, now) now.min({least}))",
                    self.below(3)
                )
            }
            _ => format!("Map.from_array([(1, {one})]).get(1).unwrap_or({other})"),
        }
    }

    fn pair(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth - 1;
        if self.once_in(3) {
            return format!("({}).pair", self.value(scope, Type::Crate, less));
        }
        let number = self.value(scope, Type::Int, less);
        format!("({number}, {})", self.value(scope, Type::Text, less))
    }

    fn table(&mut self, scope: &Scope, depth: u32) -> String {
        let less = depth - 1;
        match self.below(4) {
            0 => format!(
                "({}).group_by(fn(x) x % 3)",
                self.value(scope, Type::Ints, less)
            ),
            1 => {
                let table = self.value(scope, Type::Table, less);
                let key = self.value(scope, Type::Int, less);
                format!("({table}).remove({key})")
            }
            _ => {
                let table = self.value(scope, Type::Table, less);
                let key = self.value(scope, Type::Int, less);
                let items = self.value(scope, Type::Ints, less);
                format!("({table}).insert({key}, {items})")
            }
        }
    }
}
