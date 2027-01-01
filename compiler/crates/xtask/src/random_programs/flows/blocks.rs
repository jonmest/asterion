//! Statements: loops, ways out of them, `defer`, and closures.

use super::parts::{Around, Scope, Tasks, Type, Writer};

impl Writer {
    /// At most `most` statements, each with its line end. What they declare is in the scope then.
    pub(super) fn statements(&mut self, scope: &mut Scope, most: usize) -> String {
        let mut text = String::new();
        for _ in 0..self.below(most + 1) {
            if !self.spend() {
                break;
            }
            text.push_str(&self.statement(scope));
            text.push('\n');
        }
        text
    }

    fn statement(&mut self, scope: &mut Scope) -> String {
        if self.tasks == Tasks::Here && self.once_in(6) {
            return self.waiting(scope);
        }
        // Every other number declares a variable.
        match self.below(17) {
            3 | 4 => match self.change(scope) {
                Some(change) => change,
                None => self.declare(scope),
            },
            5 | 6 => self.tell(scope),
            7 => {
                let condition = self.condition(scope, 1);
                let yes = self.block(scope, 2);
                let no = self.block(scope, 2);
                format!("if ({condition}) {{\n{yes}}} else {{\n{no}}}")
            }
            8 | 9 => self.each(scope),
            10 | 11 => self.leave(scope),
            12 => {
                let mut inner = scope.closed();
                inner.fails = false;
                let tell = self.tell(&inner);
                let more = self.statements(&mut inner, 1);
                format!("defer {{\n{tell}\n{more}}}")
            }
            13 if scope.fails => self.attempted(scope),
            14 => self.closure(scope),
            15 => {
                let ty = if self.tasks == Tasks::Never {
                    Type::any(self)
                } else {
                    Type::concrete(self)
                };
                let handled = self.handled(scope, ty, 1);
                let name = self.name(scope);
                scope.add(&name, ty);
                format!("let {name} = {handled}\nlet _ = {name}")
            }
            _ => self.declare(scope),
        }
    }

    /// Statements whose declarations end with them.
    fn block(&mut self, scope: &Scope, most: usize) -> String {
        let mut inner = scope.clone();
        let tell = self.tell(&inner);
        format!("{tell}\n{}", self.statements(&mut inner, most))
    }

    fn declare(&mut self, scope: &mut Scope) -> String {
        let ty = Type::any(self);
        let value = self.value(scope, ty, 2);
        let name = self.name(scope);
        let changes = self.once_in(2);
        scope.add(&name, ty);
        if changes {
            scope.let_change();
        }
        let word = if changes { "let mut" } else { "let" };
        format!("{word} {name}: {} = {value}\nlet _ = {name}", ty.text())
    }

    fn tell(&mut self, scope: &Scope) -> String {
        let ty = Type::any(self);
        let word = self.word();
        let value = scope
            .pick(self, ty)
            .unwrap_or_else(|| self.value(scope, ty, 1));
        format!("Tell.tell(\"{word} ${{({value}).debug()}}\")")
    }

    /// A loop of one of the kinds.
    fn each(&mut self, scope: &Scope) -> String {
        if scope.loops > 1 {
            return self.tell(scope);
        }
        let mut inner = scope.of_loop();
        let name = self.fresh();
        let mut before = String::new();
        let head = match self.below(9) {
            0 | 1 => {
                inner.add(&name, Type::Int);
                format!("for {name} in 0..{}", self.below(5))
            }
            2 => {
                inner.add(&name, Type::Int);
                format!("for {name} in ({})", self.value(scope, Type::Ints, 1))
            }
            3 => {
                inner.add(&name, Type::Crate);
                format!("for {name} in ({})", self.value(scope, Type::Crates, 1))
            }
            4 => {
                let items = self.fresh();
                inner.add(&name, Type::Int);
                inner.add(&items, Type::Ints);
                let table = self.value(scope, Type::Table, 1);
                format!("for ({name}, {items}) in ({table})")
            }
            5 => {
                inner.add(&name, Type::Int);
                let word = self.word();
                format!("for {name} in counted(\"{word}\", 1, {})", self.below(5))
            }
            6 | 7 => {
                inner.add(&name, Type::Int);
                let (declared, stream) = self.stream_in_a_loop(scope);
                before = declared;
                format!("for {name} in {stream}")
            }
            _ => return self.while_loop(inner, &name),
        };
        let body = self.block(&inner, 4);
        format!("{before}{head} {{\n{body}}}")
    }

    /// The number of the round is a new variable in each, because a task cannot share the counter.
    fn while_loop(&mut self, mut inner: Scope, name: &str) -> String {
        let more = self.condition(&inner, 1);
        inner.add(name, Type::Int);
        let body = self.block(&inner, 4);
        let (most, rounds) = (self.below(5), self.fresh());
        format!(
            "let mut {rounds} = 0\nwhile {rounds} < {most} && ({more}) {{\n{rounds} += 1\n\
             let {name} = {rounds}\nlet _ = {name}\n{body}}}"
        )
    }

    /// Leaves the loop, the function, or all code up to where the failure is looked at.
    fn leave(&mut self, scope: &Scope) -> String {
        let condition = self.condition(scope, 1);
        if scope.around == Around::Loop && !self.once_in(4) {
            let way = ["break", "continue"].get(self.below(2)).copied();
            return format!("if ({condition}) {{ {} }}", way.unwrap_or("break"));
        }
        let way = match (self.below(6), scope.returns) {
            (2 | 3, Some(ty)) => format!("return {}", self.value(scope, ty, 1)),
            (4, _) if scope.fails => format!("Fail.raise({})", self.below(9)),
            (_, _) if scope.fails => {
                format!("Fail.raise({})", self.value(scope, Type::Text, 1))
            }
            _ => self.tell(scope),
        };
        format!("if ({condition}) {{ {way} }}")
    }

    /// A closure that a variable holds, and a call of it.
    fn closure(&mut self, scope: &mut Scope) -> String {
        let (takes, gives) = (Type::any(self), Type::any(self));
        let mut inner = scope.frozen();
        inner.fails = false;
        inner.loops += 1;
        let (closure, argument, name) = (self.fresh(), self.fresh(), self.fresh());
        inner.add(&argument, takes);
        inner.returns = Some(gives);
        let statements = self.statements(&mut inner, 2);
        let last = self.value(&inner, gives, 1);
        let passed = self.value(scope, takes, 1);
        scope.add(&name, gives);
        format!(
            "let {closure} = fn({argument}: {}) -> {} {{\nlet _ = {argument}\n{statements}{last}\n}}\n\
             let {name} = {closure}({passed})\nlet _ = {name}",
            takes.text(),
            gives.text()
        )
    }

    /// Two tasks at once, one with a limit, one for each number of an array, or a pause.
    fn waiting(&mut self, scope: &mut Scope) -> String {
        let millis = self.below(6);
        if self.once_in(3) {
            return format!("Async.sleep(Duration.millis({millis}))");
        }
        let task = scope.of_task();
        let (one, other) = (Type::any(self), Type::any(self));
        let first = self.task(&task, one);
        if self.once_in(3) {
            let name = self.fresh();
            let limit = format!("async.timeout(Duration.millis({millis})) {first}");
            return format!("let {name} = {limit}\nTell.tell(\"in time ${{{name}.debug()}}\")");
        }
        if self.once_in(3) {
            let (name, number) = (self.fresh(), self.fresh());
            let mut inner = task;
            inner.add(&number, Type::Int);
            let each = self.task(&inner, Type::Int);
            let items = self.value(scope, Type::Ints, 1);
            scope.add(&name, Type::Ints);
            return format!(
                "let {name} = async.map(({items}).take(3), parallel: 2, change: fn({number}) {{\n\
                 let _ = {number}\n{each}\n}})\nlet _ = {name}"
            );
        }
        let second = self.task(&task, other);
        let (left, right) = (self.fresh(), self.fresh());
        scope.add(&left, one);
        scope.add(&right, other);
        format!(
            "let ({left}, {right}) = async.both(fn() {first}, fn() {second})\n\
             let _ = ({left}, {right})"
        )
    }

    /// A block that waits a little and does something.
    fn task(&mut self, scope: &Scope, ty: Type) -> String {
        let mut inner = scope.clone();
        let first = self.below(4);
        let tell = self.tell(&inner);
        let statements = self.statements(&mut inner, 2);
        let last = self.value(&inner, ty, 1);
        format!("{{\nAsync.sleep(Duration.millis({first}))\n{tell}\n{statements}{last}\n}}")
    }
}
