//! The order in which the functions of a program get simpler.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_abi::Kind;
use asterion_mir::ends::{self, Panics};
use asterion_mir::{Function, FunctionId, LocalId, Program, Site, Static, StaticId};
use asterion_span::{Cores, Finished};

use crate::fresh;
use crate::inline::{self, Bodies, Body, Circle, Inliner};
use crate::loops::held;
use crate::loops::join::lengths;
use crate::loops::join::{self, Chains};
use crate::loops::room;
use crate::loops::wanted::Wanted;
use crate::order::{self, Group, Order};
use crate::passes::first::{early, emptied, taken};
use crate::passes::made::once;
use crate::passes::run;
use crate::reached;
use crate::sites::{Added, Sites};
use crate::unread::{self, Forgotten};
use crate::whole::opened;
use crate::whole::results;
use crate::whole::turns;

/// How often the code of others comes to a function: what a closure or a handler is can be known only after the
/// functions that make it came.
const ROUNDS: usize = 4;

/// How often functions are tried in the place of their calls because their loop hands on an array.
const TRIES: usize = 6;

/// How often it is assumed of a variable which function it holds. A stream has one more in it for each step that it goes
/// through.
const ASSUMED: usize = 12;

/// How many statements a function can get for a variable whose function is known. A call of an unknown function is less
/// code, and its body is there once.
const LONGER: usize = 1200;

/// Makes a program simpler. It does the same as before, also in the calls that a panic lists.
#[must_use]
pub fn simplify(program: Program, cores: Cores) -> Program {
    simplify_but(program, None, cores)
}

/// Makes a program simpler, but with one mistake: it takes a place for one that nobody reads. Without one, nothing is
/// wrong.
#[must_use]
pub fn simplify_but(mut program: Program, forgotten: Option<Forgotten>, cores: Cores) -> Program {
    let Some(blank) = blank(&mut program.statics) else {
        return program;
    };
    turns::leave_out(&mut program, blank);
    round(&mut program, blank, cores);
    let given = results::give_parts(&mut program, blank, cores);
    // First the fields, so that nobody passes one that is not read.
    let mut changed = opened::open(&mut program, cores);
    for (changed, given) in changed.iter_mut().zip(&given) {
        *changed |= given;
    }
    unread::leave_out(&mut program, &mut changed, forgotten, cores);
    let statics = &program.statics;
    let changed = program.functions.iter_mut().zip(changed).zip(given);
    let changed = changed.filter(|((_, has_changed), _)| *has_changed);
    let mut changed: Vec<Changed<'_>> = changed
        .map(|((function, _), opens_results)| Changed {
            function,
            opens_results,
        })
        .collect();
    // No code of others comes to them any more: what they call is as it was, only with less to do.
    cores.each(&mut changed, |changed| {
        let function = &mut *changed.function;
        if changed.opens_results {
            run::until_nothing_changes(function, statics, blank);
        } else {
            // Only something was left out. A second look finds nothing.
            run::once(function, statics, blank);
        }
        finish(function, statics);
    });
    reached::only_reached(&mut program);
    program
}

/// A function that gets simpler once more.
struct Changed<'program> {
    function: &'program mut Function,
    /// Whether it gives or gets the parts of objects (`results`). Then there is more to do.
    opens_results: bool,
}

/// Makes each function simpler, after those that it calls.
fn round(program: &mut Program, blank: StaticId, cores: Cores) {
    let Order {
        groups,
        group_of,
        needs,
    } = Order::of(program);
    let sites = Sites::new(mem::take(&mut program.sites), groups.len());
    let whole = Whole {
        panics: ends::panics(program),
        statics: &program.statics,
        blank,
        sites: &sites,
        group_of,
    };
    let functions = mem::take(&mut program.functions).into_iter();
    let mut functions: Vec<Option<Function>> = functions.map(Some).collect();
    let groups = groups.into_iter().enumerate();
    let groups = groups.map(|(position, group)| Work {
        position,
        functions: taken_out(group, &mut functions),
    });
    // What a function calls comes first, so that it is as simple as it gets when it comes to the call.
    let simpler = |work, done: Finished<'_, Done>| whole.simpler(work, &done);
    let done = cores.map_after(groups.collect(), &needs, simpler);
    let mut added = Vec::new();
    for done in done {
        added.push(done.sites);
        for Numbered { id, function } in done.functions {
            if let Some(place) = order::position(id).and_then(|id| functions.get_mut(id)) {
                *place = Some(function);
            }
        }
    }
    let (sites, numbers) = sites.join(added);
    program.functions = functions.into_iter().flatten().collect();
    cores.each(&mut program.functions, |function| {
        numbers.put_into_function(function);
    });
    program.sites = sites;
}

/// A function that is taken out of the program while it gets simpler.
struct Numbered {
    id: FunctionId,
    function: Function,
}

/// Takes the functions of a group out of a program.
fn taken_out(group: Group, functions: &mut [Option<Function>]) -> Vec<Numbered> {
    let taken = group.into_iter().filter_map(|id| {
        let function = functions.get_mut(order::position(id)?)?.take()?;
        Some(Numbered { id, function })
    });
    taken.collect()
}

/// A group that gets simpler.
struct Work {
    position: usize,
    functions: Vec<Numbered>,
}

/// The functions of a group, after they got simpler.
struct Done {
    functions: Vec<Numbered>,
    bodies: BTreeMap<FunctionId, Body>,
    /// The places that came to those of the program.
    sites: Vec<Site>,
}

/// What each function needs to know of the program.
struct Whole<'program> {
    panics: Panics,
    statics: &'program [Static],
    blank: StaticId,
    sites: &'program Sites,
    /// The position of the group of each function.
    group_of: Vec<Option<usize>>,
}

impl Whole<'_> {
    /// Makes the functions of a group simpler, one after the other. `done` has the groups that they call.
    fn simpler(&self, work: Work, done: &Finished<'_, Done>) -> Done {
        let Work {
            position,
            mut functions,
        } = work;
        let sites_of = |group| Some(&*done.get(group)?.sites);
        let mut inliner = Inliner {
            bodies: Bodies {
                others: &|id| {
                    let group = self.group_of.get(order::position(id)?).copied()??;
                    done.get(group)?.bodies.get(&id)
                },
                own: BTreeMap::new(),
            },
            sites: Added::new(self.sites, position, &sites_of),
            statics: self.statics,
            panics: self.panics,
            steps: BTreeSet::new(),
        };
        let circle = if functions.len() > 1 {
            Circle::WithOthers
        } else {
            Circle::Alone
        };
        for Numbered { id, function } in &mut functions {
            self.simpler_function(function, &mut inliner);
            if let Some(body) = inline::body_of(function, *id, circle, self.statics) {
                inliner.bodies.own.insert(*id, body);
            }
            // The callers got the code before this, because they may know more about its arrays.
            if inliner.has_loops(function) {
                self.know_held(function, &mut inliner);
                self.join_loops(function, &mut inliner);
                room::give(function, self.statics);
            }
        }
        Done {
            functions,
            bodies: inliner.bodies.own,
            sites: inliner.sites.finish(),
        }
    }

    fn simpler_function(&self, function: &mut Function, inliner: &mut Inliner<'_>) {
        self.get_simpler(function, inliner);
        finish(function, self.statics);
    }

    /// Lets the code of others come, and makes simpler what is there then.
    fn get_simpler(&self, function: &mut Function, inliner: &mut Inliner<'_>) {
        for _ in 0..ROUNDS {
            let has_changed = inliner.inline(function);
            run::until_nothing_changes(function, self.statics, self.blank);
            if !has_changed {
                break;
            }
        }
    }
}

impl Whole<'_> {
    /// Finds which functions the variables of loops hold, and takes the functions apart.
    fn know_held(&self, function: &mut Function, inliner: &mut Inliner<'_>) {
        let mut given_up = BTreeSet::new();
        let mut has_changed = false;
        let most = fresh::size(&function.body.0, usize::MAX) + LONGER;
        for _ in 0..ASSUMED {
            let can_come = |id| inliner.bodies.get(id).is_some();
            let Some(assumed) = held::next(function, self.statics, self.blank, &given_up, can_come)
            else {
                break;
            };
            let mut trial = function.clone();
            assumed.assume(&mut trial);
            inliner.steps.insert(assumed.function);
            self.get_simpler(&mut trial, inliner);
            if !assumed.is_proved(&trial, self.statics, self.blank)
                || fresh::size(&trial.body.0, most) > most
            {
                given_up.insert(assumed.variable);
                continue;
            }
            held::forget_proof(&mut trial.body);
            run::until_nothing_changes(&mut trial, self.statics, self.blank);
            while held::replace(&mut trial, self.statics, self.blank) {
                self.get_simpler(&mut trial, inliner);
            }
            *function = trial;
            has_changed = true;
            // What could not be assumed before may be known now.
            given_up.clear();
        }
        inliner.steps.clear();
        if has_changed {
            finish(function, self.statics);
        }
    }

    /// Joins the loops of a function that hand on an array.
    fn join_loops(&self, function: &mut Function, inliner: &mut Inliner<'_>) {
        let mut has_changed = self.inline_handing_on(function, inliner);
        if lengths::count(function, self.statics) {
            run::until_nothing_changes(function, self.statics, self.blank);
            has_changed = true;
        }
        let mut chains = Chains::default();
        while join::join(function, &mut chains, self.statics) {
            run::until_nothing_changes(function, self.statics, self.blank);
            has_changed = true;
        }
        if has_changed {
            finish(function, self.statics);
        }
    }

    /// Puts the functions in the place of their calls that go through an array of this function, as `sum` does, or that
    /// fill one for it, as `zip` does, if the array goes away then. Otherwise their loops would only share the registers
    /// with all the code around them. Gives back whether one came.
    fn inline_handing_on(&self, function: &mut Function, inliner: &mut Inliner<'_>) -> bool {
        let mut has_changed = false;
        let mut wanted = Wanted::default();
        wanted.look_at(function, self.statics);
        if !inliner.hands_on(function, &wanted) {
            return has_changed;
        }
        for _ in 0..TRIES {
            let mut longer = function.clone();
            let mut handed_on = Vec::new();
            // A function that goes through an array can come only after the one that fills it.
            for _ in 0..2 {
                wanted.look_at(&longer, self.statics);
                let more = inliner.inline_handing_on(&mut longer, &wanted);
                if more.is_empty() {
                    break;
                }
                handed_on.extend(more);
                run::until_nothing_changes(&mut longer, self.statics, self.blank);
            }
            if handed_on.is_empty() {
                break;
            }
            let mut tried = Chains::default();
            join::join(&mut longer.clone(), &mut tried, self.statics);
            let left = handed_on
                .iter()
                .filter(|one| !tried.merged.contains(&one.array));
            let left: Vec<LocalId> = left.map(|one| one.cause).collect();
            if left.is_empty() {
                *function = longer;
                has_changed = true;
            } else {
                wanted.give_up(left);
            }
        }
        has_changed
    }
}

/// Puts what a function reads where its values can change in place, and takes out the locals that it does not need. What
/// comes before knows more objects as locals each time, so this is right only after it.
fn finish(function: &mut Function, statics: &[Static]) {
    taken::take_first(function, statics);
    emptied::read_before(function);
    early::read_first(function);
    once::before_loops(function);
    reached::only_used_locals(function);
}

/// The object without fields that is a part of the program.
fn blank(statics: &mut Vec<Static>) -> Option<StaticId> {
    let position = statics.len();
    statics.push(Static::Object {
        kind: Kind::Fields,
        tag: 0,
        fields: Vec::new(),
    });
    u32::try_from(position).ok().map(StaticId)
}
