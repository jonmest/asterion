//! Handlers of `Ask` with clauses of every kind, and blocks that catch a failure.

use super::parts::{Scope, Tasks, Type, Writer};

/// What the clauses of a handler may do.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Clauses {
    /// Something after `resume`, too.
    GoOn,
    /// The value of the clause is the answer.
    End,
}

/// The answer to an operation, as code.
struct Answer {
    /// As the value of the clause.
    value: String,
    /// As the argument of `resume`, which is a `Result` if the operation can fail.
    resumed: String,
}

/// What all clauses of a `handle` have in common.
#[derive(Clone, Copy)]
struct Clause<'names> {
    /// The type of the `handle`.
    ty: Type,
    /// The name of the number that an operation gets.
    number: &'names str,
    clauses: Clauses,
    /// Whether the code around the `handle` can fail, as the value of a `stop` can then.
    can_fail: bool,
}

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
        let scope = &if tasks == Tasks::Never {
            scope.closed()
        } else {
            scope.unchanging()
        };
        let number = self.fresh();
        let clause = Clause {
            ty,
            number: &number,
            clauses,
            can_fail: false,
        };
        // A clause and the handled code must not both name a value that may be a function, because
        // a task can run a clause while the handled code runs.
        let (ask, find, kept, keep) = self.without_own(|writer| {
            let ask = writer.clause(scope, clause, Type::Int);
            let find = writer.clause(scope, clause, Type::Text);
            let kept = writer.fresh();
            let keep = writer.keep_clause(scope, clause, &kept);
            (ask, find, kept, keep)
        });
        format!(
            "handle {{\nTell.tell(\"asked ${{Ask.ask({first})}}\")\n{statements}{last}\n}} {{\n\
             Ask.ask({number}) => {{\nlet _ = {number}\n{ask}\n}}\n\
             Ask.find({number}) => {{\nlet _ = {number}\n{find}\n}}\n\
             Ask.keep({kept}, {number}) => {{\nlet _ = {number}\n{keep}\n}}\n}}"
        )
    }

    /// What an operation is answered with: text is what `Ask.find` finds, which can fail.
    fn answer(&mut self, scope: &Scope, answer: Type) -> Answer {
        if answer != Type::Text {
            let value = self.value(scope, answer, 1);
            return Answer {
                resumed: value.clone(),
                value,
            };
        }
        match self.below(3) {
            0 => {
                let found = format!("Ask.find({})", self.value(scope, Type::Int, 0));
                Answer {
                    value: format!("{found}?"),
                    resumed: found,
                }
            }
            1 => {
                let word = self.value(scope, Type::Text, 0);
                Answer {
                    value: format!("Fail.raise({word})"),
                    resumed: format!("Err({word})"),
                }
            }
            _ => {
                let value = self.value(scope, Type::Text, 1);
                Answer {
                    resumed: format!("Ok({value})"),
                    value,
                }
            }
        }
    }

    fn clause(&mut self, scope: &Scope, clause: Clause<'_>, answer: Type) -> String {
        let clause = Clause {
            can_fail: scope.fails,
            ..clause
        };
        let mut scope = scope.closed();
        // A failure in a clause is an answer, and not each operation can have each one.
        scope.fails = false;
        scope.add(clause.number, Type::Int);
        let before = self.statements(&mut scope, 1);
        let early = self.answer(&scope, answer);
        let answer = self.answer(&scope, answer);
        self.around(scope, clause, &before, &[answer, early])
    }

    fn keep_clause(&mut self, scope: &Scope, clause: Clause<'_>, kept: &str) -> String {
        let clause = Clause {
            can_fail: scope.fails,
            ..clause
        };
        let mut scope = scope.closed();
        // A failure in a clause is an answer, and not each operation can have each one.
        scope.fails = false;
        scope.add(clause.number, Type::Int);
        let before = format!("Tell.tell(\"kept ${{{kept}.debug()}}\")\n");
        let answer = || Answer {
            value: kept.to_owned(),
            resumed: kept.to_owned(),
        };
        self.around(scope, clause, &before, &[answer(), answer()])
    }

    /// Answers with the value, at the end or before it, stops the code in some branch, or does more after the answer.
    fn around(
        &mut self,
        mut scope: Scope,
        clause: Clause<'_>,
        before: &str,
        [answer, early]: &[Answer; 2],
    ) -> String {
        let ty = clause.ty;
        let ways = if clause.clauses == Clauses::GoOn {
            9
        } else {
            6
        };
        let way = self.below(ways);
        if way < 2 {
            return format!("{before}{}", answer.value);
        }
        if way < 6 {
            let condition = self.condition(&scope, 1);
            let stopped = match self.below(6) {
                0 if clause.can_fail => format!("Fail.raise({})", self.below(9)),
                1 if clause.can_fail => {
                    format!("Fail.raise({})", self.value(&scope, Type::Text, 1))
                }
                _ => self.value(&scope, ty, 1),
            };
            let Answer { value, .. } = answer;
            let early = &early.value;
            return match way {
                2 => format!("{before}if ({condition}) {{ stop {stopped} }} else {{ {value} }}"),
                3 => format!("{before}if ({condition}) {{ stop {stopped} }}\n{value}"),
                4 => format!("{before}if ({condition}) {{ return {early} }}\n{value}"),
                _ => {
                    let other = self.condition(&scope, 1);
                    format!(
                        "{before}for turn in 0..3 {{\nif turn == 1 && ({condition}) {{ return {early} }}\n\
                         if ({other}) {{ stop {stopped} }}\n}}\n{value}"
                    )
                }
            };
        }
        let out = self.fresh();
        scope.add(&out, ty);
        let after = self.statements(&mut scope, 2);
        let last = self.value(&scope, ty, 1);
        let resumed = &answer.resumed;
        format!("{before}let {out} = resume({resumed})\nlet _ = {out}\n{after}{last}")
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
