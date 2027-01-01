//! Finds the calls whose function can come to their place, and does it.

use std::mem;

use asterion_span::{ItemId, UnorderedMap};

use crate::calls::{self, Moved};
use crate::copies::body;
use crate::copies::closures::callee::{self, Callee, State};
use crate::copies::closures::found;
use crate::copies::closures::graft::{self, Argument, Graft, Known};
use crate::copies::closures::returns::{self, Exit};
use crate::copies::closures::states;
use crate::copies::within::{Implementations, Outside, Within};
use crate::in_place;
use crate::pattern::Pattern;
use crate::traits::{Need, Used};
use crate::tree::{Body, Expr, ExprId, LoopId, Program, Step, VariableId};
use crate::ty::Ty;

/// How deep functions can be inside of each other.
const DEPTH: usize = 6;

/// How many expressions can come to a body.
const MOST: usize = 4000;

/// How many expressions a closure can have that comes to more than one place.
const SMALL: usize = 40;

/// How often a function can call one that it gets, and still have it there each time.
const CALLS: usize = 3;

impl Program {
    /// The program with the functions that get a function at their calls, where the call says which
    /// function they get.
    #[must_use]
    pub fn with_closures_in_place(mut self) -> Self {
        let callees = callee::all(&self);
        self.put(&callees, Wanted::All);
        // What is in the place of all of its calls is not needed any more.
        match (&self.main, &self.tests[..]) {
            (None, []) => self,
            (Some(_), []) => self.for_main(),
            (_, _) => self.for_tests(),
        }
    }

    /// The program with `fold`, and functions like it, at the calls that write the function for a state that can
    /// have arrays: `items.fold([], fn(all, item) all.push(item))` becomes the loop with `all = all.push(item)`
    /// that a person would write, so that the array changes in place (EXP-07).
    #[must_use]
    pub fn with_states_in_place(mut self) -> Self {
        let callees = callee::with_state(&self);
        self.put(&callees, Wanted::States);
        self
    }

    fn put(&mut self, callees: &UnorderedMap<ItemId, Callee>, wanted: Wanted) {
        let mut functions = mem::take(&mut self.functions);
        let mut tests = mem::take(&mut self.tests);
        let mut implementations = Implementations::default();
        for implementation in &self.implementations {
            implementations.insert(implementation.id, implementation);
        }
        let whole = Whole {
            program: self,
            callees,
            implementations: &implementations,
            wanted,
        };
        for function in &mut functions {
            let around = Around {
                function: Some(function.id),
                names: &function.type_parameters,
                needs: &function.needs,
            };
            whole.body(&mut function.body, around);
        }
        for test in &mut tests {
            let around = Around {
                function: None,
                names: &[],
                needs: &[],
            };
            whole.body(&mut test.body, around);
        }
        drop(implementations);
        self.functions = functions;
        self.tests = tests;
    }
}

/// Which calls get the code of what they call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    /// All that can.
    All,
    /// Those whose function has a state that can have arrays, if the call has the closure for it.
    States,
}

/// What the bodies need to know of the program.
struct Whole<'program> {
    program: &'program Program,
    callees: &'program UnorderedMap<ItemId, Callee>,
    implementations: &'program Implementations<'program>,
    wanted: Wanted,
}

/// The function whose body gets the code of others.
#[derive(Clone, Copy)]
struct Around<'function> {
    function: Option<ItemId>,
    names: &'function [String],
    needs: &'function [Need],
}

impl Whole<'_> {
    /// Looks at the calls in a body, the outer ones first, so that a call in a closure is looked at
    /// where the closure is in the end.
    fn body(&self, body: &mut Body, around: Around<'_>) {
        let calls = |expression: &Expr| matches!(expression, Expr::Call { used, .. } if self.callees.get(&used.function).is_some());
        if self.wanted == Wanted::States
            && !(body.expressions.iter()).any(|(_, expression)| calls(expression))
        {
            return;
        }
        let most = body.expressions.len().saturating_add(MOST);
        let mut left = vec![Left {
            id: body.value,
            depth: 0,
        }];
        let closures = found::closures_in(body);
        let place = Place {
            around,
            closures: &closures,
        };
        while let Some(Left { id, mut depth }) = left.pop() {
            if depth < DEPTH
                && body.expressions.len() < most
                && let Some(placed) = self.placed(body, id, place)
            {
                body.expressions[id] = placed;
                depth += 1;
            }
            let children = in_place::children(&body.expressions[id]).into_iter();
            left.extend(children.map(|link| Left {
                id: link.expr,
                depth,
            }));
        }
        body::without_unused(body);
    }

    /// What a call becomes. `None` if it stays.
    fn placed(&self, body: &mut Body, id: ExprId, place: Place<'_>) -> Option<Expr> {
        let Expr::Call {
            used,
            arguments,
            effects,
        } = body.expressions[id].clone()
        else {
            return None;
        };
        let callee = self.callees.get(&used.function)?;
        if used.member.is_some()
            || place.around.function == Some(used.function)
            || !callee.keeps_effects_apart(&used.types)
        {
            return None;
        }
        let mut functions = functions_of(callee, body, &arguments, place.closures)?;
        if self.wanted == Wanted::States {
            states::find(self.program, callee, body, &mut functions)?;
        }
        let Typed {
            from,
            types,
            result,
        } = self.typed(callee, &used, place.around)?;
        for (function, ty) in functions.iter().zip(&types) {
            self.check_returns(body, function.as_ref(), ty)?;
        }
        let blank = self.blank(&from, from.value, &result).ok()?;

        let mut graft = Graft::new(&from, body);
        graft.handlers = effects.handlers;
        let steps = bind(&mut graft, &arguments, &functions);
        let exit = blank.map(|blank| {
            let around = LoopId(graft.loops + graft::loops_of(&from));
            let exit = Exit::new(graft.into, result, around);
            graft.exit = Some(exit);
            (exit, blank)
        });
        let mut value = graft.expr(from.value);
        let (copied, known) = (graft.copied, graft.known);
        graft::note_places(body, &copied, id, &from);
        if let Some((exit, blank)) = exit {
            let code = exit.around(body, blank, value);
            value = body.expressions.alloc(code);
        }
        for known in known {
            let is_it = |function: &&Given| function.expression == known.function;
            let given = functions.iter().flatten().find(is_it);
            if let Some(state) = given.and_then(|function| function.state) {
                states::put(body, known, &copied, state);
            } else {
                self.apply(body, known, &types, &functions);
            }
        }
        Some(Expr::Block {
            steps: steps.into(),
            value,
        })
    }

    /// The code of a function with the types of a call. `None` if Core cannot say one of them there.
    fn typed(&self, callee: &Callee, used: &Used, around: Around<'_>) -> Option<Typed> {
        let function = &callee.function;
        let more = isize::try_from(around.needs.len()).ok()?
            - isize::try_from(function.needs.len()).ok()?;
        let within = Within {
            names: &function.type_parameters,
            types: &used.types,
            needs: &function.needs,
            evidence: &used.evidence,
            more,
            outside: Some(Outside {
                names: around.names,
                needs: around.needs,
            }),
            ..Within::nothing(self.implementations)
        };
        Some(Typed {
            types: within.types(&callee.ty.parameters)?,
            result: within.ty(&callee.ty.result)?,
            from: within.body(&function.body)?,
        })
    }

    /// Whether the `return`s of a closure can go away. One with a new state gives it to the variable that has
    /// the state.
    fn check_returns(&self, body: &Body, function: Option<&Given>, ty: &Ty) -> Option<()> {
        let Some(function) = function.filter(|function| function.state.is_none()) else {
            return Some(());
        };
        let (Expr::Closure { value, .. }, Ty::Function { result, .. }) =
            (&body.expressions[function.expression], ty)
        else {
            return Some(());
        };
        self.blank(body, *value, result).ok().map(|_| ())
    }

    /// The first value of the result of some code, if it has a `return`.
    fn blank(&self, body: &Body, code: ExprId, result: &Ty) -> Result<Option<Expr>, NoValue> {
        if returns::returns(body, code).is_empty() {
            return Ok(None);
        }
        let first = returns::blank(self.program, result);
        first.map(Some).ok_or(NoValue)
    }

    /// Puts the code of a function where it is called.
    fn apply(&self, body: &mut Body, known: Known, types: &[Ty], functions: &[Option<Given>]) {
        let Expr::Apply {
            arguments, effects, ..
        } = body.expressions[known.apply].clone()
        else {
            return;
        };
        if let Expr::Function(used) = &body.expressions[known.function] {
            body.expressions[known.apply] = Expr::Call {
                used: used.clone(),
                arguments,
                effects,
            };
            return;
        }
        let mut given = functions.iter().zip(types);
        let given = given.find_map(|(function, ty)| {
            let function = function.as_ref()?;
            let Ty::Function { result, .. } = ty else {
                return None;
            };
            (function.expression == known.function).then_some((function.is_moved, &**result))
        });
        let Some((is_moved, result)) = given else {
            return;
        };
        let closure = if is_moved {
            known.function
        } else {
            copy_of(body, known.function)
        };
        let Expr::Closure {
            parameters, value, ..
        } = body.expressions[closure].clone()
        else {
            return;
        };

        let steps = parameters.iter().zip(&arguments);
        let steps = steps.map(|(parameter, argument)| Step {
            pattern: (body.patterns).alloc(Pattern::Variable(*parameter, None)),
            value: *argument,
        });
        let steps: Vec<_> = steps.collect();
        move_in(body, value, (known.apply, &effects.handlers));
        let blank = self.blank(body, value, result).ok().flatten();
        body.expressions[known.apply] = Expr::Block {
            steps: steps.into(),
            value: without_returns(body, value, blank.map(|blank| (result.clone(), blank))),
        };
    }
}

/// A type has no value that can be written, so a call whose code ends early stays.
struct NoValue;

/// Code that is left to look at.
struct Left {
    id: ExprId,
    /// How many functions it came with.
    depth: usize,
}

/// What a body says about its calls.
#[derive(Clone, Copy)]
struct Place<'body> {
    around: Around<'body>,
    /// The variables that always are the same closure, or the same function.
    closures: &'body UnorderedMap<VariableId, ExprId>,
}

/// A function with the types of a call.
struct Typed {
    from: Body,
    types: Box<[Ty]>,
    result: Ty,
}

/// Keeps the arguments of a call in variables for the parameters. A function goes to its calls
/// instead, and a variable that never changes stays what it is.
fn bind(graft: &mut Graft<'_>, arguments: &[ExprId], functions: &[Option<Given>]) -> Vec<Step> {
    let mut steps = Vec::new();
    let from = graft.from;
    for ((parameter, argument), function) in from.parameters.iter().zip(arguments).zip(functions) {
        if let Some(function) = function {
            let function = Argument::Function(function.expression);
            graft.arguments.insert(*parameter, function);
            continue;
        }
        if let Some(same) = found::unchanged(graft.into, *argument)
            && !from.variables[*parameter].is_mutable
        {
            let same = Argument::Variable(same);
            graft.arguments.insert(*parameter, same);
            continue;
        }
        let variable = graft.variable(*parameter);
        steps.push(Step {
            pattern: (graft.into.patterns).alloc(Pattern::Variable(variable, None)),
            value: *argument,
        });
    }
    steps
}

/// Tells the code of a closure where it is now: what caught the failures of the call, and which calls
/// are around it.
pub(super) fn move_in(body: &mut Body, value: ExprId, call: (ExprId, &[VariableId])) {
    let (apply, handlers) = call;
    for id in found::code_here(body, value) {
        let mut expression = body.expressions[id].clone();
        let moved = Moved {
            id,
            listed: calls::listed(&expression),
            is_later: false,
        };
        if let Expr::Call { effects, .. }
        | Expr::Apply { effects, .. }
        | Expr::BuiltIn { effects, .. }
        | Expr::Perform { effects, .. } = &mut expression
        {
            graft::catch(body, effects, handlers);
            body.expressions[id] = expression;
        }
        body.places.put_inside(moved, apply);
    }
}

/// The code of a closure without its `return`s. `first` is the type of its result and any value of it,
/// if there is a `return`.
fn without_returns(body: &mut Body, value: ExprId, first: Option<(Ty, Expr)>) -> ExprId {
    let Some((result, blank)) = first else {
        return value;
    };
    let around = LoopId(graft::loops_of(body));
    let exit = Exit::new(body, result, around);
    for id in returns::returns(body, value) {
        if let Expr::Return(value) = body.expressions[id] {
            body.expressions[id] = exit.leave(body, value);
        }
    }
    let code = exit.around(body, blank, value);
    body.expressions.alloc(code)
}

/// A function that a call gives to another one.
pub(super) struct Given {
    /// The closure, or the function as a value.
    pub(super) expression: ExprId,
    /// Whether the closure itself goes to its place, because it is called in only one.
    pub(super) is_moved: bool,
    /// What the callee does with the values that it gives, if they are a state that can have arrays.
    pub(super) state: Option<State>,
}

/// The functions among the arguments of a call that the callee calls. `None` if it has none, so that
/// nothing is won.
fn functions_of(
    callee: &Callee,
    body: &Body,
    arguments: &[ExprId],
    closures: &UnorderedMap<VariableId, ExprId>,
) -> Option<Vec<Option<Given>>> {
    let functions: Vec<_> = (arguments.iter().zip(&callee.called))
        .map(|(argument, called)| {
            let calls = (*called).filter(|calls| *calls <= CALLS)?;
            let mut expression = *argument;
            let mut is_moved = calls <= 1;
            if let Expr::Variable(variable) = &body.expressions[expression] {
                expression = *closures.get(variable)?;
                is_moved = false;
            }
            if let Expr::Closure { value, .. } = &body.expressions[expression] {
                if !is_moved && !is_small(body, *value) {
                    return None;
                }
            } else if !matches!(body.expressions[expression], Expr::Function(_)) {
                return None;
            }
            Some(Given {
                expression,
                is_moved,
                state: None,
            })
        })
        .collect();
    let has_one = functions.iter().any(Option::is_some);
    (has_one && functions.len() == callee.function.body.parameters.len()).then_some(functions)
}

/// Whether a closure is so short that its code can be there several times.
fn is_small(body: &Body, value: ExprId) -> bool {
    let Some(code) = body::code_from(body, value, SMALL) else {
        return false;
    };
    code.iter().all(|id| {
        !matches!(
            body.expressions[*id],
            Expr::Handle { .. } | Expr::Resume(_) | Expr::Defer { .. }
        )
    })
}

/// A copy of a closure in the same body.
fn copy_of(body: &mut Body, closure: ExprId) -> ExprId {
    let from = body.clone();
    let mut graft = Graft::new(&from, body);
    // The variables that it uses from outside stay the same.
    let own = found::own_variables(&from, closure);
    for (variable, _) in from.variables.iter() {
        if !own.contains(&variable) {
            graft
                .arguments
                .insert(variable, Argument::Variable(variable));
        }
    }
    let copy = graft.expr(closure);
    let copied = graft.copied;
    for expression in copied {
        body.places.same(expression.is, expression.was);
    }
    copy
}
