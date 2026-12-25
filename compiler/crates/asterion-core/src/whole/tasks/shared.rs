//! Variables that a clause of a `handle` and the code under it both use, where one of the two gets there
//! as an argument of a function (EFF-33).
//!
//! The check of a single body (`asterion-check`) sees a `handle` whose clause and whose code name the same
//! variable. It cannot see that `counting` in `counting(note) { ... }` calls `note` in a clause, for one
//! task, while the block runs in others. So each function has a summary: which of its parameters it calls
//! in a clause, and which ones under that `handle`. A call that gives it two functions which share a
//! variable is then the same mistake as a `handle` that is written out.

use asterion_span::{ItemId, UnorderedMap};

use crate::in_place;
use crate::traits::Used;
use crate::tree::{Body, Expr, ExprId, Handler, Program, VariableId};
use crate::ty::Ty;
use crate::whole::tasks::find::CodeOf;
use crate::whole::tasks::names::{Name, Names};
use crate::whole::tasks::summary::{self, Known};

/// How often the summaries are made again, at most, as for the other check of tasks (ARC-20).
const ROUNDS: usize = 64;

/// A variable that two functions use, which can run at the same time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedArguments {
    /// Where it is.
    pub code: CodeOf,
    /// The call, or the `handle`.
    pub at: ExprId,
    /// The function that is called, if it is known.
    pub function: Option<ItemId>,
    /// What a clause runs: the argument, if `at` is a call.
    pub in_clause: ExprId,
    /// What runs under the `handle`.
    pub under: ExprId,
    /// The variable that both use. `None` if it is one that somebody else passes.
    pub variable: Option<String>,
}

/// Two parameters of a function: it calls the first in a clause of a `handle`, and the second in the code
/// under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pair {
    in_clause: usize,
    under: usize,
    /// `Async` and the type parameters among the effects of the code under the `handle`. Without any, it
    /// runs no tasks.
    waits: Vec<Ty>,
}

/// A place in a body where functions meet.
struct Site<'program> {
    at: ExprId,
    what: What<'program>,
    /// As in [`Pair`], for the code under the `handle` or for the call.
    waits: Vec<Ty>,
}

enum What<'program> {
    Handle {
        clauses: Vec<ExprId>,
        value: ExprId,
    },
    Call {
        used: &'program Used,
        arguments: &'program [ExprId],
    },
    /// A call of a function value with these functions, of which nobody knows what it does with them.
    Unknown {
        arguments: Vec<ExprId>,
    },
}

/// How the tasks of some code run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tasks {
    /// At the same time, as far as is known here.
    AtOnce,
    /// One after the other.
    InTurn,
}

/// A body with its places.
struct Code<'program> {
    names: Names<'program>,
    sites: Vec<Site<'program>>,
}

type Pairs = UnorderedMap<ItemId, Vec<Pair>>;

impl Body {
    /// Whether two functions of the code share a variable, or call the same parameter, where tasks may run
    /// them at the same time. Only then can [`Program::shared_arguments`] find something, and it depends on
    /// the functions that are called.
    #[must_use]
    pub fn passes_shared_variables(&self, async_effect: Option<ItemId>) -> bool {
        let code = Code::new(self, async_effect);
        code.sites.iter().any(|site| {
            let sides: Vec<Side> = match &site.what {
                What::Handle { clauses, value } => {
                    vec![code.side(site.at, clauses), code.side(*value, &[*value])]
                }
                What::Call { arguments, .. } => code.sides(arguments),
                What::Unknown { arguments } => code.sides(arguments),
            };
            !site.waits.is_empty() && code.has_shared(&sides)
        })
    }
}

impl Program {
    /// The variables that two functions can use at the same time, in the order of the code.
    #[must_use]
    pub fn shared_arguments(&self, async_effect: Option<ItemId>) -> Vec<SharedArguments> {
        let known = Known::new(self, async_effect);
        let functions = self.functions.iter();
        let codes: Vec<(ItemId, Code<'_>)> = functions
            .map(|function| (function.id, Code::new(&function.body, async_effect)))
            .collect();
        let pairs = pairs(&known, &codes);
        let mut found = Vec::new();
        for (id, code) in &codes {
            let meetings = code.meetings(&known, &pairs).into_iter();
            found.extend(meetings.filter_map(|one| code.problem(CodeOf::Function(*id), &one)));
        }
        for (position, test) in self.tests.iter().enumerate() {
            let code = Code::new(&test.body, async_effect);
            let meetings = code.meetings(&known, &pairs).into_iter();
            found.extend(meetings.filter_map(|one| code.problem(CodeOf::Test(position), &one)));
        }
        found
    }
}

/// The pairs of all functions, each with what the functions do that it calls.
fn pairs(known: &Known<'_>, codes: &[(ItemId, Code<'_>)]) -> Pairs {
    let mut pairs = Pairs::default();
    let takes_functions = |code: &Code<'_>| {
        let mut parameters = code.names.body.parameters.iter();
        parameters.any(|parameter| code.names.is_function(*parameter))
    };
    let codes: Vec<_> = codes
        .iter()
        .filter(|(_, code)| takes_functions(code))
        .collect();
    for _ in 0..ROUNDS {
        let mut has_more = false;
        for (id, code) in &codes {
            let mut own: Vec<Pair> = Vec::new();
            for pair in code.meetings(known, &pairs).iter().flat_map(Meeting::pairs) {
                if !own.contains(&pair) {
                    own.push(pair);
                }
            }
            let before = pairs.get(id).map_or(0, Vec::len);
            if own.len() > before {
                pairs.insert(*id, own);
                has_more = true;
            }
        }
        if !has_more {
            break;
        }
    }
    pairs
}

/// What a clause runs, and what runs under its `handle`.
struct Meeting {
    at: ExprId,
    function: Option<ItemId>,
    in_clause: Side,
    under: Side,
    waits: Vec<Ty>,
}

/// The code of one of the two, and what it uses.
struct Side {
    code: ExprId,
    names: Vec<Name>,
}

impl Side {
    /// The parameters of the function around it that it may call.
    fn parameters(&self) -> impl Iterator<Item = usize> {
        self.names.iter().filter_map(|name| match name {
            Name::Parameter(position) => Some(*position),
            Name::Variable(_) | Name::Given(_) => None,
        })
    }
}

impl Meeting {
    fn pairs(&self) -> impl Iterator<Item = Pair> {
        self.in_clause.parameters().flat_map(move |in_clause| {
            self.under.parameters().map(move |under| Pair {
                in_clause,
                under,
                waits: self.waits.clone(),
            })
        })
    }
}

/// What two functions share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Both {
    Use(VariableId),
    /// Whatever the function shares that somebody passes, and that both of them call.
    CallWhatIsPassed,
}

impl<'program> Code<'program> {
    fn new(body: &'program Body, async_effect: Option<ItemId>) -> Self {
        let mut code = Self {
            names: Names::new(body),
            sites: Vec::new(),
        };
        let mut open = vec![(body.value, Tasks::AtOnce)];
        while let Some((id, tasks)) = open.pop() {
            let expression = &body.expressions[id];
            if tasks == Tasks::AtOnce {
                code.sites.extend(site(body, id, async_effect));
            }
            // `async.simulate` and whatever else handles `Async` runs one task at a time.
            let is_call = matches!(expression, Expr::Call { effects, .. }
                if waits(&effects.row, async_effect).is_empty());
            let passed = if is_call { Tasks::InTurn } else { tasks };
            let inside = in_place::children(expression).into_iter().rev();
            open.extend(inside.map(|link| {
                let is_closure = matches!(body.expressions[link.expr], Expr::Closure { .. });
                (link.expr, if is_closure { passed } else { tasks })
            }));
        }
        code
    }

    /// Everything in this code that can run at the same time.
    fn meetings(&self, known: &Known<'_>, pairs: &Pairs) -> Vec<Meeting> {
        let sites = self.sites.iter();
        sites
            .flat_map(|site| self.meetings_at(site, known, pairs))
            .collect()
    }

    fn meetings_at(&self, site: &Site<'_>, known: &Known<'_>, pairs: &Pairs) -> Vec<Meeting> {
        let of_two = |in_clause: ExprId, under: ExprId| Meeting {
            at: site.at,
            function: None,
            in_clause: self.side(in_clause, &[in_clause]),
            under: self.side(under, &[under]),
            waits: site.waits.clone(),
        };
        match &site.what {
            What::Handle { clauses, value } => vec![Meeting {
                in_clause: self.side(site.at, clauses),
                ..of_two(*value, *value)
            }],
            What::Call { used, arguments } => {
                let pairs = pairs_of_call(known, pairs, used, &site.waits).into_iter();
                let pairs = pairs.filter(|pair| !pair.waits.is_empty());
                let meetings = pairs.filter_map(|pair| {
                    let in_clause = arguments.get(pair.in_clause)?;
                    let under = arguments.get(pair.under)?;
                    Some(Meeting {
                        function: Some(used.function),
                        waits: pair.waits,
                        ..of_two(*in_clause, *under)
                    })
                });
                meetings.collect()
            }
            What::Unknown { arguments } => {
                let twos = arguments.iter().enumerate().flat_map(|(position, one)| {
                    let others = arguments.iter().skip(position + 1);
                    others.map(move |other| (*one, *other))
                });
                twos.map(|(one, other)| of_two(one, other)).collect()
            }
        }
    }

    fn side(&self, code: ExprId, codes: &[ExprId]) -> Side {
        Side {
            code,
            names: self.names.of(codes),
        }
    }

    /// The arguments that are functions.
    fn sides(&self, arguments: &[ExprId]) -> Vec<Side> {
        let functions = arguments.iter();
        let functions = functions.filter(|id| is_function(self.names.body, **id));
        functions.map(|id| self.side(*id, &[*id])).collect()
    }

    fn has_shared(&self, sides: &[Side]) -> bool {
        sides.iter().enumerate().any(|(position, one)| {
            sides.iter().skip(position + 1).any(|other| {
                let mut same = one.parameters();
                same.any(|same| other.parameters().any(|other| other == same))
                    || self.shared(one, other).is_some()
            })
        })
    }

    /// The first variable that both sides use.
    fn problem(&self, code: CodeOf, meeting: &Meeting) -> Option<SharedArguments> {
        let variable = match self.shared(&meeting.in_clause, &meeting.under)? {
            Both::Use(variable) => Some(self.names.body.variables[variable].name.clone()),
            Both::CallWhatIsPassed => None,
        };
        Some(SharedArguments {
            code,
            at: meeting.at,
            function: meeting.function,
            in_clause: meeting.in_clause.code,
            under: meeting.under.code,
            variable,
        })
    }

    fn shared(&self, one: &Side, other: &Side) -> Option<Both> {
        let mut found = one.names.iter().flat_map(|one| {
            let others = other.names.iter();
            others.filter_map(|other| self.both(*one, *other))
        });
        found.next()
    }

    fn both(&self, one: Name, other: Name) -> Option<Both> {
        match (one, other) {
            (Name::Variable(one), Name::Variable(other)) if one == other => Some(Both::Use(one)),
            (Name::Given(one), Name::Given(other)) if one == other => Some(Both::CallWhatIsPassed),
            (Name::Given(given), Name::Variable(variable))
            | (Name::Variable(variable), Name::Given(given))
                if self.names.is_around(variable, given) =>
            {
                Some(Both::Use(variable))
            }
            (Name::Variable(_) | Name::Given(_) | Name::Parameter(_), _) => None,
        }
    }
}

/// The pairs of a called function, with what its type parameters stand for. One of a trait has those of each
/// of its implementations.
fn pairs_of_call(known: &Known<'_>, pairs: &Pairs, used: &Used, waits: &[Ty]) -> Vec<Pair> {
    if used.member.is_some() {
        let members = known.members(used.function).iter();
        let all = members.filter_map(|member| pairs.get(member)).flatten();
        let all = all.map(|pair| Pair {
            waits: waits.to_vec(),
            ..pair.clone()
        });
        return all.collect();
    }
    let (Some(function), Some(own)) = (known.function(used.function), pairs.get(&used.function))
    else {
        return Vec::new();
    };
    let own = own.iter().map(|pair| {
        let types = pair.waits.iter();
        let types = types
            .flat_map(|ty| summary::single(&ty.with_types(&function.type_parameters, &used.types)));
        let types = types.filter(|ty| known.is_async(ty) || is_unknown(ty));
        Pair {
            waits: types.collect(),
            ..*pair
        }
    });
    own.collect()
}

/// The place that an expression is, if it is one.
fn site(body: &Body, at: ExprId, async_effect: Option<ItemId>) -> Option<Site<'_>> {
    let expression = &body.expressions[at];
    if let Expr::Handle {
        handlers, value, ..
    } = expression
    {
        let waits = waits_in(body, *value, async_effect);
        let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
        let what = What::Handle {
            clauses: clauses.map(|clause| clause.value).collect(),
            value: *value,
        };
        let can_run = !handles_async(body, handlers, async_effect) && !waits.is_empty();
        return can_run.then_some(Site { at, what, waits });
    }
    if let Expr::Call {
        used,
        arguments,
        effects,
    } = expression
    {
        let waits = waits(&effects.row, async_effect);
        let what = What::Call { used, arguments };
        return Some(Site { at, what, waits });
    }
    let Expr::Apply {
        arguments, effects, ..
    } = expression
    else {
        return None;
    };
    let waits = waits(&effects.row, async_effect);
    let arguments = arguments.iter().copied();
    let what = What::Unknown {
        arguments: arguments.filter(|id| is_function(body, *id)).collect(),
    };
    (!waits.is_empty()).then_some(Site { at, what, waits })
}

/// `Async` and the type parameters that are among the effects of the calls in some code. What a closure
/// does is in the effects of whoever calls it, unless that one handles it.
fn waits_in(body: &Body, value: ExprId, async_effect: Option<ItemId>) -> Vec<Ty> {
    let mut found: Vec<Ty> = Vec::new();
    let mut open = vec![value];
    while let Some(id) = open.pop() {
        let expression = &body.expressions[id];
        if let Expr::Closure { .. } = expression {
            continue;
        }
        if let Expr::Handle {
            handlers, value, ..
        } = expression
            && handles_async(body, handlers, async_effect)
        {
            // Whoever handles `Async` runs no tasks, but the clauses can.
            let inner = waits_in(body, *value, async_effect);
            found.extend(inner.into_iter().filter(is_unknown));
            let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
            open.extend(clauses.map(|clause| clause.value));
            continue;
        }
        if let Expr::Call { effects, .. }
        | Expr::Apply { effects, .. }
        | Expr::BuiltIn { effects, .. }
        | Expr::Perform { effects, .. } = expression
        {
            found.extend(waits(&effects.row, async_effect));
        }
        let inside = in_place::children(expression);
        open.extend(inside.into_iter().map(|link| link.expr));
    }
    let mut once = Vec::new();
    for ty in found {
        if !once.contains(&ty) {
            once.push(ty);
        }
    }
    once
}

/// `Async` and the effects of a row that are not known here.
fn waits(row: &Ty, async_effect: Option<ItemId>) -> Vec<Ty> {
    let effects = summary::single(row).into_iter();
    effects
        .filter(|ty| is_unknown(ty) || is_async(ty, async_effect))
        .collect()
}

fn handles_async(body: &Body, handlers: &[Handler], async_effect: Option<ItemId>) -> bool {
    let mut handlers = handlers.iter();
    handlers.any(|handler| is_async(&body.variables[handler.variable].ty, async_effect))
}

fn is_async(ty: &Ty, async_effect: Option<ItemId>) -> bool {
    matches!(ty, Ty::Effect { id, .. } if Some(*id) == async_effect)
}

fn is_unknown(ty: &Ty) -> bool {
    matches!(ty, Ty::Parameter(_) | Ty::Associated(_))
}

/// Whether an argument is a function that may share a variable: one that is written there, or a variable.
fn is_function(body: &Body, id: ExprId) -> bool {
    let expression = &body.expressions[id];
    if let Expr::Variable(variable) = expression {
        return matches!(body.variables[*variable].ty, Ty::Function { .. });
    }
    matches!(expression, Expr::Closure { .. })
}
