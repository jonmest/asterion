//! Follows each effect from where the code of a function uses it out to who handles it.

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::built_in::{AsyncOperation, BuiltIn};
use crate::in_place;
use crate::pattern::Pattern;
use crate::traits::Used;
use crate::tree::{Body, Effects, Expr, ExprId, Handler, Return, Step, VariableId};
use crate::ty::Ty;
use crate::whole::tasks::find::{CodeOf, HandlerOf, Unreachable};
use crate::whole::tasks::later;
use crate::whole::tasks::summary::{self, Known, Summary};

/// What is around the code that is looked at.
enum Around {
    /// A `handle` with these effects.
    Handle {
        id: ExprId,
        effects: Vec<Ty>,
        clauses: Clauses,
    },
    /// A call that gets the code as an argument.
    Call {
        /// The effects of the call. One of the code that is not among them does not leave the call: the
        /// function handles it, or only keeps the code.
        row: Vec<Ty>,
        /// The effects for which the function calls the code under a `handle` that goes on after `resume`.
        under: Vec<Ty>,
        function: Option<ItemId>,
    },
    /// A scope, or a limit of time: the code runs in another task.
    Task,
}

/// Whether a clause of a `handle` does something after `resume`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clauses {
    GoOn,
    End,
}

/// Where an effect ends that goes out through the code around it.
enum End {
    /// Something handles it that a task can reach, or it is not used here.
    Handled,
    /// A handler that does something after `resume`.
    /// The number says which one it is.
    GoesOn(HandlerOf, usize, Task),
    /// The caller of the function has the handler.
    Leaves(Task),
}

/// Whether an effect is used in a task of its own, as seen from its handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Task {
    Same,
    Other,
}

/// A place where a task uses an effect that it cannot reach the handler of.
struct Found {
    used: ExprId,
    effect: Ty,
    handler: HandlerOf,
    /// The number of the handler.
    number: usize,
}

pub(super) struct Walk<'program> {
    known: &'program Known<'program>,
    body: &'program Body,
    /// What is around the code, each with a number that nothing else has.
    around: Vec<(usize, Around)>,
    numbers: usize,
    /// The closures that variables hold.
    closures: UnorderedMap<VariableId, ExprId>,
    /// The closures that were looked at where a variable stands for them, with what was around it.
    seen: UnorderedSet<(VariableId, usize)>,
    summary: Summary,
    found: Vec<Found>,
}

impl<'program> Walk<'program> {
    pub(super) fn new(known: &'program Known<'program>, body: &'program Body) -> Self {
        let mut walk = Self {
            known,
            body,
            around: Vec::new(),
            numbers: 0,
            closures: closures(body),
            seen: UnorderedSet::default(),
            summary: Summary::default(),
            found: Vec::new(),
        };
        walk.visit(body.value);
        walk
    }

    pub(super) fn summary(self) -> Summary {
        self.summary
    }

    pub(super) fn problems(self, code: CodeOf) -> Vec<Unreachable> {
        let found = self.found.into_iter();
        let problems = found.map(|found| Unreachable {
            code,
            used: found.used,
            effect: found.effect,
            handler: found.handler,
        });
        problems.collect()
    }

    fn visit(&mut self, id: ExprId) {
        let expression = &self.body.expressions[id];
        if let Expr::Call {
            used,
            arguments,
            effects,
        } = expression
        {
            self.call(id, used, arguments, effects);
        } else if let Expr::Apply {
            function,
            arguments,
            effects,
        } = expression
        {
            self.applied(id, *function, effects);
            for argument in arguments {
                let around = Around::Call {
                    row: summary::single(&effects.row),
                    under: Vec::new(),
                    function: None,
                };
                self.inside(around, *argument);
            }
        } else if let Expr::Function(used) = expression {
            for effect in self.known.of_call(used).effects {
                self.used(id, &effect, Task::Other);
            }
        } else if let Expr::Variable(variable) = expression {
            self.variable(id, *variable);
        } else if let Expr::BuiltIn {
            function:
                BuiltIn::Async(AsyncOperation::Scope | AsyncOperation::Spawn | AsyncOperation::Timeout),
            arguments,
            ..
        } = expression
        {
            // The function that these get is not run by the task that calls them, or not in its place.
            for argument in arguments {
                self.inside(Around::Task, *argument);
            }
        } else if let Expr::Handle {
            handlers,
            value,
            on_return,
            ..
        } = expression
        {
            self.handle(id, handlers, *value, *on_return);
        } else {
            if let Expr::Perform { effects, .. } = expression {
                self.used(id, &effects.row, Task::Same);
            }
            for link in in_place::children(expression) {
                self.visit(link.expr);
            }
        }
    }

    fn handle(&mut self, id: ExprId, handlers: &[Handler], value: ExprId, end: Option<Return>) {
        let body = self.body;
        let taken = handlers.iter();
        let taken = taken.flat_map(|handler| summary::single(&body.variables[handler.variable].ty));
        let around = Around::Handle {
            id,
            effects: taken.collect(),
            clauses: if later::goes_on_after_resume(body, handlers) {
                Clauses::GoOn
            } else {
                Clauses::End
            },
        };
        self.inside(around, value);
        let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
        let clauses = clauses.map(|clause| clause.value);
        let codes = clauses.chain(end.map(|ending| ending.value));
        for code in codes {
            self.visit(code);
        }
    }

    fn inside(&mut self, around: Around, code: ExprId) {
        self.numbers += 1;
        self.around.push((self.numbers, around));
        self.visit(code);
        self.around.pop();
    }

    fn call(&mut self, id: ExprId, used: &Used, arguments: &[ExprId], effects: &Effects) {
        self.used(id, &effects.row, Task::Same);
        if self.known.calls_unknown(used) {
            self.unknown(id, &effects.row);
        }
        let summary = self.known.of_call(used);
        for effect in &summary.effects {
            self.used(id, effect, Task::Other);
        }
        for (position, argument) in arguments.iter().enumerate() {
            let under = summary.under.iter();
            let under = under.filter(|under| under.parameter == position);
            let around = Around::Call {
                row: summary::single(&effects.row),
                under: under.map(|under| under.effect.clone()).collect(),
                function: Some(used.function),
            };
            self.inside(around, *argument);
        }
    }

    /// A call of a function value.
    fn applied(&mut self, id: ExprId, function: ExprId, effects: &Effects) {
        self.used(id, &effects.row, Task::Same);
        self.visit(function);
        // A variable says itself what it holds.
        let is_known = matches!(
            self.body.expressions[function],
            Expr::Closure { .. } | Expr::Function(_) | Expr::Variable(_)
        );
        if !is_known {
            self.unknown(id, &effects.row);
        }
    }

    /// A variable. If it holds a function, whoever gets it calls it.
    fn variable(&mut self, id: ExprId, variable: VariableId) {
        if let Some(closure) = self.closures.get(&variable).copied() {
            let innermost = self.around.last().map_or(0, |(number, _)| *number);
            if self.seen.insert((variable, innermost)) {
                self.visit(closure);
            }
            return;
        }
        let body = self.body;
        let Ty::Function { effects, .. } = &body.variables[variable].ty else {
            return;
        };
        let mut parameters = body.parameters.iter();
        let Some(parameter) = parameters.position(|parameter| *parameter == variable) else {
            return self.unknown(id, effects);
        };
        for effect in summary::single(effects) {
            match self.end_of(&effect, Task::Same) {
                End::GoesOn(_, _, Task::Same) => self.summary.add_under(parameter, &effect),
                End::GoesOn(handler, number, Task::Other) => {
                    self.report(id, &effect, handler, number);
                }
                End::Leaves(Task::Other) => self.summary.add_effect(&effect),
                End::Leaves(Task::Same) | End::Handled => {}
            }
        }
    }

    /// A function value whose code is not known. If it can wait, it can also run tasks.
    fn unknown(&mut self, id: ExprId, row: &Ty) {
        let can_wait = summary::single(row)
            .iter()
            .any(|ty| self.known.is_async(ty));
        self.used(id, row, if can_wait { Task::Other } else { Task::Same });
    }

    /// The effects of `row` are used at `id`, in this task or in others.
    fn used(&mut self, id: ExprId, row: &Ty, task: Task) {
        for effect in summary::single(row) {
            match self.end_of(&effect, task) {
                End::GoesOn(handler, number, Task::Other) => {
                    self.report(id, &effect, handler, number);
                }
                End::Leaves(Task::Other) => self.summary.add_effect(&effect),
                End::GoesOn(_, _, Task::Same) | End::Leaves(Task::Same) | End::Handled => {}
            }
        }
    }

    /// Keeps the first place where tasks use an effect of a handler.
    fn report(&mut self, used: ExprId, effect: &Ty, handler: HandlerOf, number: usize) {
        let mut found = self.found.iter();
        if !found.any(|found| found.number == number && found.effect == *effect) {
            self.found.push(Found {
                used,
                effect: effect.clone(),
                handler,
                number,
            });
        }
    }

    /// Goes out from the innermost thing around to the one that handles an effect.
    fn end_of(&self, effect: &Ty, task: Task) -> End {
        if self.known.is_async(effect) {
            return End::Handled;
        }
        let mut task = task;
        for (number, around) in self.around.iter().rev() {
            match around {
                Around::Task => task = Task::Other,
                Around::Handle {
                    id,
                    effects,
                    clauses,
                } if effects.contains(effect) => {
                    return match clauses {
                        Clauses::GoOn => End::GoesOn(HandlerOf::Handle(*id), *number, task),
                        Clauses::End => End::Handled,
                    };
                }
                Around::Handle { .. } => {}
                Around::Call {
                    under,
                    function: Some(function),
                    ..
                } if under.contains(effect) => {
                    return End::GoesOn(HandlerOf::Function(*function), *number, task);
                }
                Around::Call { row, .. } if !row.contains(effect) => return End::Handled,
                Around::Call { row, .. } => {
                    // Whoever handles `Async` runs the tasks itself.
                    let waits = |ty: &Ty| self.known.is_async(ty) || matches!(ty, Ty::Parameter(_));
                    if !row.iter().any(waits) {
                        task = Task::Same;
                    }
                }
            }
        }
        End::Leaves(task)
    }
}

/// The closures that variables get their values from, as in `let f = fn() 1`.
fn closures(body: &Body) -> UnorderedMap<VariableId, ExprId> {
    let mut closures = UnorderedMap::default();
    for (_, expression) in body.expressions.iter() {
        let Expr::Block { steps, .. } = expression else {
            continue;
        };
        for Step { pattern, value } in steps {
            if let (Pattern::Variable(variable, ..), Expr::Closure { .. }) =
                (&body.patterns[*pattern], &body.expressions[*value])
            {
                closures.insert(*variable, *value);
            }
        }
    }
    closures
}
