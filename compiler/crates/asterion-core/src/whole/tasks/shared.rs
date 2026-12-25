//! Variables that a clause of a `handle` and the code under it both use, where one of the two gets there
//! as an argument of a function (EFF-33).
//!
//! The check of a single body (`asterion-check`) sees a `handle` whose clause and whose code name the same
//! variable. It cannot see that `counting` in `counting(note) { ... }` calls `note` in a clause, for one
//! task, while the block runs in others. So each function has a summary: which of its parameters it calls
//! in a clause, and which ones under that `handle`. A call that gives it two functions which share a
//! variable is then the same mistake as a `handle` that is written out.

use asterion_span::{ItemId, UnorderedMap};

use crate::traits::Used;
use crate::tree::{Body, ExprId, Program, VariableId};
use crate::ty::Ty;
use crate::whole::tasks::find::CodeOf;
use crate::whole::tasks::names::{Name, Names};
use crate::whole::tasks::sites::{self, Simulated, Site, What};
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
        let code = Code::new(self, &Simulated::default(), async_effect);
        code.sites.iter().any(|site| {
            let sides: Vec<Side> = match &site.what {
                What::Handle { clauses, value } => {
                    vec![code.side(site.at, clauses), code.side(*value, &[*value])]
                }
                What::Call { arguments, .. } => code.sides(arguments),
                What::Unknown { arguments } => code.sides(arguments),
                What::Value(_) => Vec::new(),
            };
            !site.waits.is_empty() && code.has_shared(&sides)
        })
    }
}

impl Program {
    /// The variables that two functions can use at the same time, in the order of the code. The tasks of a test take
    /// turns, so there are none.
    #[must_use]
    pub fn shared_arguments(&self, async_effect: Option<ItemId>) -> Vec<SharedArguments> {
        let known = Known::new(self, async_effect);
        let functions = self.functions.iter();
        let simulated = sites::simulated(&self.functions, async_effect);
        let code = |body| Code::new(body, &simulated, async_effect);
        let codes = functions.map(|function| (function.id, code(&function.body)));
        let codes: Vec<(ItemId, Code<'_>)> = codes.collect();
        let pairs = pairs(&known, &codes);
        let mut found = Vec::new();
        for (id, code) in &codes {
            let meetings = code.meetings(&known, &pairs).into_iter();
            found.extend(meetings.filter_map(|one| code.problem(CodeOf::Function(*id), &one)));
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
    /// Whether a function that is used as a value calls one argument twice at the same time.
    is_twice: bool,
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
    fn new(body: &'program Body, simulated: &Simulated, async_effect: Option<ItemId>) -> Self {
        Self {
            names: Names::new(body),
            sites: sites::sites(body, simulated, async_effect),
        }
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
            is_twice: false,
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
                    let can_share = |id| sites::can_share(self.names.body, id);
                    (can_share(*in_clause) && can_share(*under)).then(|| Meeting {
                        function: Some(used.function),
                        waits: pair.waits,
                        ..of_two(*in_clause, *under)
                    })
                });
                meetings.collect()
            }
            // Somebody can call it with one function that changes a variable, and then it calls that twice.
            What::Value(used) => {
                let pairs = pairs_of_call(known, pairs, used, &site.waits).into_iter();
                let twice = pairs.filter(|pair| pair.in_clause == pair.under);
                // Which function of a trait it is, and so what waits, is known only where it is called.
                let twice = twice.filter(|pair| used.member.is_some() || !pair.waits.is_empty());
                let meetings = twice.map(|pair| Meeting {
                    function: Some(used.function),
                    waits: pair.waits,
                    is_twice: true,
                    ..of_two(site.at, site.at)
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
        let functions = functions.filter(|id| sites::can_share(self.names.body, **id));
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
        let shared = self.shared(&meeting.in_clause, &meeting.under);
        let variable = match shared {
            Some(Both::Use(variable)) => Some(self.names.body.variables[variable].name.clone()),
            Some(Both::CallWhatIsPassed) => None,
            None if meeting.is_twice => None,
            None => return None,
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
        let types = types.filter(|ty| known.is_async(ty) || sites::is_unknown(ty));
        Pair {
            waits: types.collect(),
            ..*pair
        }
    });
    own.collect()
}
