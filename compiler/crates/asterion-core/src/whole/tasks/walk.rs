//! Follows each effect from where the code of a function uses it out to who handles it.

use std::mem;

use asterion_span::{ItemId, UnorderedMap};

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
    /// A closure. Only code in one is run by the call around it: `sum(async.map(..))` has the result of its argument
    /// before it begins.
    Closure,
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

/// How a function value is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    /// It is called where it is.
    Called,
    /// The call around it gets it.
    Given,
}

/// Whether an effect is used in a task of its own, as seen from its handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Task {
    Same,
    Other,
}

/// An effect that some code uses.
#[derive(Clone)]
struct Uses {
    at: ExprId,
    effect: Ty,
    task: Task,
    /// The parameter of the function whose value uses it, if it is not the code itself.
    parameter: Option<usize>,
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
    /// What leaves the code of each of them. It is looked at once, however often the variable is used.
    leaving_closures: UnorderedMap<VariableId, Vec<Uses>>,
    /// What leaves the function, or the closure of a variable that is looked at.
    leaving: Vec<Uses>,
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
            leaving_closures: UnorderedMap::default(),
            leaving: Vec::new(),
            summary: Summary::default(),
            found: Vec::new(),
        };
        walk.visit(body.value);
        for uses in mem::take(&mut walk.leaving) {
            if uses.task == Task::Other {
                walk.summary.add_effect(&uses.effect);
            }
        }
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
            self.function(id, used, Use::Given);
        } else if let Expr::Variable(variable) = expression {
            self.variable(id, *variable, Use::Given);
        } else if let Expr::Closure { .. } = expression {
            self.closure(id, Use::Given);
        } else if let Expr::Block { steps, value } = expression {
            for step in steps {
                self.step(*step);
            }
            self.visit(*value);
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
                self.used(id, &effects.row, Task::Same, Use::Called);
            }
            for link in in_place::children(expression) {
                self.visit(link.expr);
            }
        }
    }

    /// A step of a block. A closure that it gives a variable does nothing before somebody calls it, but what is wrong
    /// inside of it is wrong.
    fn step(&mut self, Step { pattern, value }: Step) {
        if let Pattern::Variable(variable, ..) = self.body.patterns[pattern]
            && self.closures.get(&variable) == Some(&value)
        {
            self.of_closure(variable, value);
        } else {
            self.visit(value);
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
        self.used(id, &effects.row, Task::Same, Use::Called);
        if self.known.calls_unknown(used) {
            self.unknown(id, &effects.row, Use::Called);
        }
        self.function(id, used, Use::Called);
        let summary = self.known.of_call(used);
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
        self.used(id, &effects.row, Task::Same, Use::Called);
        let called = &self.body.expressions[function];
        if let Expr::Variable(variable) = called {
            self.variable(function, *variable, Use::Called);
        } else if let Expr::Function(used) = called {
            self.function(function, used, Use::Called);
        } else if let Expr::Closure { .. } = called {
            self.closure(function, Use::Called);
        } else {
            self.visit(function);
            self.unknown(id, &effects.row, Use::Called);
        }
    }

    /// The code of a closure, which runs here or in the call around it.
    fn closure(&mut self, id: ExprId, how: Use) {
        if let Expr::Closure { value, .. } = &self.body.expressions[id] {
            match how {
                Use::Called => self.visit(*value),
                Use::Given => self.inside(Around::Closure, *value),
            }
        }
    }

    /// What the tasks of a declared function use.
    fn function(&mut self, id: ExprId, function: &Used, how: Use) {
        for effect in self.known.of_call(function).effects {
            self.used(id, &effect, Task::Other, how);
        }
    }

    /// A variable. If it holds a function, it is called here, or whoever gets it calls it.
    fn variable(&mut self, id: ExprId, variable: VariableId, how: Use) {
        if let Some(closure) = self.closures.get(&variable).copied() {
            for uses in self.of_closure(variable, closure) {
                self.goes_out(uses, how);
            }
            return;
        }
        let body = self.body;
        let Ty::Function { effects, .. } = &body.variables[variable].ty else {
            return;
        };
        let mut parameters = body.parameters.iter();
        let Some(parameter) = parameters.position(|parameter| *parameter == variable) else {
            return self.unknown(id, effects, how);
        };
        for effect in summary::single(effects) {
            let uses = Uses {
                at: id,
                effect,
                task: Task::Same,
                parameter: Some(parameter),
            };
            self.goes_out(uses, how);
        }
    }

    /// What leaves the code of the closure that a variable holds, wherever it is called.
    fn of_closure(&mut self, variable: VariableId, closure: ExprId) -> Vec<Uses> {
        if let Some(known) = self.leaving_closures.get(&variable) {
            return known.clone();
        }
        let around = mem::take(&mut self.around);
        let leaving = mem::take(&mut self.leaving);
        self.closure(closure, Use::Called);
        self.around = around;
        let own = mem::replace(&mut self.leaving, leaving);
        self.leaving_closures.insert(variable, own.clone());
        own
    }

    /// Takes an effect to whoever handles it.
    fn goes_out(&mut self, uses: Uses, how: Use) {
        match self.end_of(&uses.effect, uses.task, how) {
            End::GoesOn(handler, number, Task::Other) => {
                self.report(uses.at, &uses.effect, handler, number);
            }
            End::GoesOn(_, _, Task::Same) => {
                if let Some(parameter) = uses.parameter {
                    self.summary.add_under(parameter, &uses.effect);
                }
            }
            End::Leaves(task) => self.leaves(Uses { task, ..uses }),
            End::Handled => {}
        }
    }

    fn leaves(&mut self, uses: Uses) {
        let mut others = self.leaving.iter();
        let is_there = others.any(|other| {
            (other.task, other.parameter) == (uses.task, uses.parameter)
                && other.effect == uses.effect
        });
        if !is_there {
            self.leaving.push(uses);
        }
    }

    /// A function value whose code is not known. If it can wait, it can also run tasks.
    fn unknown(&mut self, id: ExprId, row: &Ty, how: Use) {
        let can_wait = summary::single(row)
            .iter()
            .any(|ty| self.known.is_async(ty));
        let task = if can_wait { Task::Other } else { Task::Same };
        self.used(id, row, task, how);
    }

    /// The effects of `row` are used at `id`, in this task or in others.
    fn used(&mut self, id: ExprId, row: &Ty, task: Task, how: Use) {
        for effect in summary::single(row) {
            let uses = Uses {
                at: id,
                effect,
                task,
                parameter: None,
            };
            self.goes_out(uses, how);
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
    fn end_of(&self, effect: &Ty, task: Task, how: Use) -> End {
        if self.known.is_async(effect) {
            return End::Handled;
        }
        let mut task = task;
        // Whether the next call or scope outwards is what runs the code.
        let mut is_given = how == Use::Given;
        for (number, around) in self.around.iter().rev() {
            if let Around::Call { .. } | Around::Task = around
                && !mem::take(&mut is_given)
            {
                continue;
            }
            match around {
                Around::Closure => is_given = true,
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
