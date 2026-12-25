//! Handlers of `Ask` with clauses of every kind, and blocks that catch a failure.

use super::parts::{Clauses, Scope, Tasks, Type, Writer};

impl Writer {
    /// A `handle` whose value has the type.
    pub(super) fn handled(&mut self, scope: &Scope, ty: Type, depth: u32) -> String {
        let first = self.value(scope, Type::Int, 0);
        let mut inner = scope.clone();
        // A native task cannot reach a handler that goes on after `resume`.
        let tasks = self.tasks;
        let clauses = if tasks != Tasks::Here || self.once_in(3) {
            Clauses::GoOn
        } else {
            Clauses::End
        };
        if tasks == Tasks::Here && clauses == Clauses::GoOn {
            self.tasks = Tasks::Elsewhere;
            inner.loops = 9;
        }
        let statements = self.statements(&mut inner, 3);
        let last = self.value(&inner, ty, depth);
        self.tasks = tasks;
        self.clauses = clauses;
        let scope = &if tasks == Tasks::Never {
            scope.closed()
        } else {
            scope.unchanging()
        };
        let number = self.fresh();
        let ask = self.clause(scope, ty, &number, Type::Int);
        let find = self.clause(scope, ty, &number, Type::Text);
        let kept = self.fresh();
        let keep = self.keep_clause(scope, ty, &number, &kept);
        format!(
            "handle {{\nTell.tell(\"asked ${{Ask.ask({first})}}\")\n{statements}{last}\n}} {{\n\
             Ask.ask({number}) => {{\nlet _ = {number}\n{ask}\n}}\n\
             Ask.find({number}) => {{\nlet _ = {number}\n{find}\n}}\n\
             Ask.keep({kept}, {number}) => {{\nlet _ = {number}\n{keep}\n}}\n}}"
        )
    }

    /// What `resume` gets for an operation: text is what `Ask.find` finds.
    fn answer(&mut self, scope: &Scope, answer: Type) -> String {
        if answer != Type::Text {
            return self.value(scope, answer, 1);
        }
        match self.below(3) {
            0 => format!("Ask.find({})", self.value(scope, Type::Int, 0)),
            1 => format!("Err({})", self.value(scope, Type::Text, 0)),
            _ => format!("Ok({})", self.value(scope, Type::Text, 1)),
        }
    }

    fn clause(&mut self, scope: &Scope, ty: Type, number: &str, answer: Type) -> String {
        let mut scope = scope.closed();
        scope.add(number, Type::Int);
        let clauses = self.clauses;
        let before = self.statements(&mut scope, 1);
        self.clauses = clauses;
        let answer = self.answer(&scope, answer);
        self.around(scope, ty, &before, &answer)
    }

    fn keep_clause(&mut self, scope: &Scope, ty: Type, number: &str, kept: &str) -> String {
        let mut scope = scope.closed();
        scope.add(number, Type::Int);
        let before = format!("Tell.tell(\"kept ${{{kept}.debug()}}\")\n");
        self.around(scope, ty, &before, kept)
    }

    /// Goes on at once, goes on and does more after it, or sometimes does not go on.
    fn around(&mut self, mut scope: Scope, ty: Type, before: &str, answer: &str) -> String {
        let ways = if self.clauses == Clauses::GoOn { 6 } else { 4 };
        match self.below(ways) {
            0 | 1 => format!("{before}resume({answer})"),
            2 | 3 => {
                let condition = self.condition(&scope, 1);
                let stopped = self.value(&scope, ty, 1);
                format!("{before}if ({condition}) {{ {stopped} }} else {{ resume({answer}) }}")
            }
            _ => {
                let out = self.fresh();
                scope.add(&out, ty);
                let after = self.statements(&mut scope, 2);
                let last = self.value(&scope, ty, 1);
                format!("{before}let {out} = resume({answer})\nlet _ = {out}\n{after}{last}")
            }
        }
    }

    /// Code whose failure with a text is looked at here.
    pub(super) fn attempted(&mut self, scope: &mut Scope) -> String {
        let ty = Type::any(self);
        let mut inner = scope.closed();
        let statements = self.statements(&mut inner, 3);
        let condition = self.condition(&inner, 1);
        let word = self.word();
        let other = self.condition(&inner, 1);
        let last = self.value(&inner, ty, 1);
        let (found, name) = (self.fresh(), self.fresh());
        let text = ty.text();
        let mut after = scope.clone();
        after.add(&name, ty);
        let in_ok = self.statements(&mut after, 1);
        let mut failed = scope.clone();
        failed.add(&name, Type::Text);
        let in_err = self.statements(&mut failed, 1);
        let number = self.below(9);
        let made = format!(
            "let {found}: Result[{text}, String] = attempt {{\n{statements}\
             if ({condition}) {{ Fail.raise(\"{word}\") }}\n\
             if ({other}) {{ Fail.raise({number}) }}\n{last}\n}}?\n"
        );
        format!(
            "{made}match {found} {{\nOk({name}) => {{\nTell.tell(\"ok ${{{name}.debug()}}\")\n{in_ok}}}\n\
             Err({name}) => {{\nTell.tell(\"err ${{{name}}}\")\n{in_err}}}\n}}\n"
        )
    }
}
