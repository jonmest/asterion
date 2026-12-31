//! Finds the functions that always make the object that they give back, and what it consists of.

use std::collections::{BTreeMap, VecDeque};

use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, LocalId, Program, Statement, Static,
    StaticField, Value, blocks,
};
use asterion_span::Cores;

use super::layout::{Layout, Slot, Variant, WordClass};
use super::origins::{self, Origins, Source};
use super::useful;
use crate::order;

/// How many words come in the place of an object, at most: with the stop signal and one to spare, as many as the calling
/// convention has registers for.
const WORDS: usize = 6;

/// How many objects can be around a field whose words are all given back.
const DEPTH: usize = 2;

/// How often something new can be known of a function. Each time there is a variant more, or one has fewer words.
const CHANGES: usize = 16;

/// How many functions a processor takes at once.
const TOGETHER: usize = 64;

/// What is known of the result of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Known {
    /// Nothing yet: so far, it only gives back what it gets from functions like this.
    Nothing,
    /// It is always made right there.
    Made(Layout),
    /// It can be something else.
    Other,
}

/// The functions whose results come in words, and those that call one of them.
pub(crate) struct Found {
    /// For each function whose result comes in words, what these are.
    pub(crate) layouts: Vec<Option<Layout>>,
    /// Whether each function calls one of those.
    pub(crate) calls: Vec<bool>,
}

/// Finds them in a program.
pub(crate) fn find_in(program: &Program, cores: Cores) -> Found {
    let functions: Vec<&Function> = program.functions.iter().collect();
    let parts = functions.chunks(TOGETHER).collect();
    let ends = cores.map(parts, |part: &[&Function]| {
        part.iter()
            .map(|function| Ends::of(function))
            .collect::<Vec<Ends>>()
    });
    let ends: Vec<Ends> = ends.into_iter().flatten().collect();
    let mut known = vec![Known::Nothing; ends.len()];
    for other in called_otherwise(program, &ends) {
        if let Some(known) = order::position(other).and_then(|at| known.get_mut(at)) {
            *known = Known::Other;
        }
    }
    let mut called = Vec::new();
    let ends = ends.into_iter().map(|ends| {
        called.push(ends.called);
        ends.returned
    });
    let ends: Vec<Vec<LocalId>> = ends.collect();
    let candidates = (program.functions.iter().zip(ends).zip(&mut known)).enumerate();
    let candidates = candidates.filter_map(|(at, ((function, returned), known))| {
        let is_object = |local: &LocalId| {
            let local = order::local_of(function, *local);
            local.is_some_and(|local| local.class == Class::Object)
        };
        if returned.is_empty() || !returned.iter().all(is_object) {
            *known = Known::Other;
        }
        (*known == Known::Nothing).then_some((at, function, returned))
    });
    let candidates = candidates.collect();
    let candidates: Vec<Candidate<'_>> =
        cores.map(candidates, |(at, function, returned)| Candidate {
            at,
            origins: Origins::of(function),
            returned,
        });
    find(&candidates, &called, &program.statics, &mut known);
    let mut layouts: Vec<Option<Layout>> = known.into_iter().map(finished).collect();
    let calls_one = |layouts: &[Option<Layout>]| -> Vec<bool> {
        let gives_words = |called: &FunctionId| {
            let layout = order::position(*called).and_then(|at| layouts.get(at));
            matches!(layout, Some(Some(_)))
        };
        let calls = called.iter().map(|called| called.iter().any(gives_words));
        calls.collect()
    };
    useful::keep(program, &calls_one(&layouts), &mut layouts, cores);
    Found {
        calls: calls_one(&layouts),
        layouts,
    }
}

/// A function whose result may come in words.
struct Candidate<'program> {
    at: usize,
    origins: Origins<'program>,
    returned: Vec<LocalId>,
}

/// Looks at the functions until each fits to what is known of all that it calls. Whenever something new is known of a
/// function, its callers are looked at again. One that changes too often counts as `Other`, which is new to its callers
/// as well: otherwise they would keep a list in which a variant is missing.
fn find(
    candidates: &[Candidate<'_>],
    called: &[Vec<FunctionId>],
    statics: &[Static],
    known: &mut [Known],
) {
    let mut callers: BTreeMap<FunctionId, Vec<usize>> = BTreeMap::new();
    for (place, candidate) in candidates.iter().enumerate() {
        for called in called.get(candidate.at).into_iter().flatten() {
            callers.entry(*called).or_default().push(place);
        }
    }
    let mut looks = vec![Looks::default(); candidates.len()];
    // Most functions come before those that they call.
    let mut left: VecDeque<usize> = (0..candidates.len()).rev().collect();
    while let Some(place) = left.pop_front() {
        let (Some(candidate), Some(looks_here)) = (candidates.get(place), looks.get_mut(place))
        else {
            continue;
        };
        looks_here.is_done = true;
        let at = candidate.at;
        let Some(before) = known.get(at).filter(|known| **known != Known::Other) else {
            continue;
        };
        let look = Look {
            origins: &candidate.origins,
            statics,
            known,
        };
        let mut found = look.all_of(&candidate.returned, 0);
        if *before == found {
            continue;
        }
        looks_here.changes += 1;
        if looks_here.changes > CHANGES {
            found = Known::Other;
        }
        if let Some(known) = known.get_mut(at) {
            *known = found;
        }
        let id = u32::try_from(at).map(FunctionId);
        let callers = id.ok().and_then(|id| callers.get(&id));
        for caller in callers.into_iter().flatten() {
            if let Some(looks) = looks.get_mut(*caller)
                && looks.is_done
            {
                looks.is_done = false;
                left.push_back(*caller);
            }
        }
    }
}

/// How often a function was looked at.
#[derive(Clone, Default)]
struct Looks {
    changes: usize,
    /// Whether nothing is new since then.
    is_done: bool,
}

/// The words that a function gives back in the end, if there are not too many.
fn finished(known: Known) -> Option<Layout> {
    let Known::Made(layout) = known else {
        return None;
    };
    let fits = |layout: &Layout| (1..=WORDS).contains(&layout.words().len());
    let layout = if fits(&layout) { layout } else { layout.flat() };
    (layout.has_fields() && fits(&layout)).then_some(layout)
}

/// What a function gives back, and which others it names.
#[derive(Default)]
struct Ends {
    returned: Vec<LocalId>,
    /// Those that it calls.
    called: Vec<FunctionId>,
    /// Those of which it makes closures.
    closures: Vec<FunctionId>,
}

impl Ends {
    fn of(function: &Function) -> Self {
        let mut ends = Self::default();
        let mut left = vec![&function.body];
        while let Some(Block(statements)) = left.pop() {
            for statement in statements {
                if let Statement::Return(local) = statement {
                    ends.returned.push(*local);
                } else if let Statement::Let(_, Value::Closure(function, _)) = statement {
                    ends.closures.push(*function);
                } else if let Statement::Let(_, Value::Call(called, ..)) = statement {
                    ends.called.push(*called);
                }
                left.extend(blocks::inner_blocks(statement));
            }
        }
        ends
    }
}

/// The functions that somebody calls without their name.
fn called_otherwise(program: &Program, ends: &[Ends]) -> Vec<FunctionId> {
    let mut found: Vec<FunctionId> = Vec::new();
    for (id, function) in (0..).map(FunctionId).zip(&program.functions) {
        if function.convention != Convention::Code {
            found.push(id);
        }
    }
    for object in &program.statics {
        if let Static::Object { fields, .. } = object {
            found.extend(fields.iter().filter_map(|field| match field {
                StaticField::Code(function) => Some(*function),
                StaticField::Static(_) | StaticField::Number(_) => None,
            }));
        }
    }
    found.extend(ends.iter().flat_map(|ends| &ends.closures));
    found.extend(program.start.iter().chain(&program.main));
    found.extend(program.tests.iter().map(|test| test.function));
    found
}

/// Looks at the objects of one function.
struct Look<'look, 'program> {
    origins: &'look Origins<'program>,
    statics: &'look [Static],
    known: &'look [Known],
}

impl Look<'_, '_> {
    /// What is right for the objects in all of these locals.
    fn all_of(&self, locals: &[LocalId], depth: usize) -> Known {
        let mut all = Known::Nothing;
        for local in locals {
            let Some(sources) = self.origins.sources(*local) else {
                return Known::Other;
            };
            for source in sources {
                all = match (all, self.source(source, depth)) {
                    (known, Known::Nothing) | (Known::Nothing, known) => known,
                    (Known::Made(one), Known::Made(other)) => {
                        one.join(&other).map_or(Known::Other, Known::Made)
                    }
                    (Known::Other, _) | (_, Known::Other) => Known::Other,
                };
            }
            if all == Known::Other {
                break;
            }
        }
        all
    }

    fn source(&self, source: Source<'_>, depth: usize) -> Known {
        let layout = match source {
            Source::New(tag, fields) => {
                let slots = fields.iter().map(|field| self.slot(*field, depth));
                let slots: Option<Vec<Slot>> = slots.collect();
                slots.map(|slots| one_variant(tag, Variant { slots, empty: None }))
            }
            Source::Static(id) => {
                let Some(Static::Object { tag, fields, .. }) =
                    origins::static_object(self.statics, id)
                else {
                    return Known::Other;
                };
                let slots = fields.iter().map(static_slot).collect();
                let slots: Option<Vec<Slot>> = slots;
                let empty = fields.is_empty().then_some(id);
                slots.map(|slots| one_variant(*tag, Variant { slots, empty }))
            }
            Source::Call(called, arguments) => {
                let known = order::position(called).and_then(|called| self.known.get(called));
                match known {
                    Some(Known::Made(layout)) => layout.with_classes(&|class| {
                        let class = self.origins.class_here(class, arguments)?;
                        self.origins.word_class(class)
                    }),
                    Some(Known::Nothing) => return Known::Nothing,
                    Some(Known::Other) | None => None,
                }
            }
        };
        layout.map_or(Known::Other, Known::Made)
    }

    fn slot(&self, field: LocalId, depth: usize) -> Option<Slot> {
        let class = self.origins.local(field)?.class;
        let word = Slot::Word(self.origins.word_class(class)?);
        if depth + 1 >= DEPTH || class != Class::Object {
            return Some(word);
        }
        Some(match self.all_of(&[field], depth + 1) {
            // A type can be inside of itself, so the list ends here.
            Known::Made(layout) if layout.has_fields() => Slot::Inside(layout.flat()),
            Known::Made(_) | Known::Nothing | Known::Other => word,
        })
    }
}

fn one_variant(tag: u16, variant: Variant) -> Layout {
    Layout([(tag, variant)].into())
}

fn static_slot(field: &StaticField) -> Option<Slot> {
    match field {
        StaticField::Number(_) => Some(Slot::Word(WordClass::Number)),
        StaticField::Static(_) => Some(Slot::Word(WordClass::Object)),
        StaticField::Code(_) => None,
    }
}
