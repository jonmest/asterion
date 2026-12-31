//! The check of MIR (ARC-19): it runs after the lowering and after the counts are added, and finds
//! the mistakes of the compiler that would make a native program crash or leave objects alive.

use crate::mistake::{Mistake, Named, Place, What};
use crate::rules::handlers::{self, Kept};
use crate::rules::marks::{self, Captured};
use crate::rules::numbers::Numbers;
use crate::rules::words::{self, Unnamed};
use crate::rules::{emptied, kept, passed, stops, structure};
use crate::walk;
use asterion_mir::ends;
use asterion_mir::ends::{Ends, Panics};
use asterion_mir::{Class, Function, FunctionId, GlobalId, Local, LocalId, Program, StaticId};
use asterion_span::Cores;

/// What has been done to MIR, which says what the check can expect of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// It was lowered from Core, without counts: every local has a value where it is used.
    Lowered,
    /// The counts were added: also, every reference is let go of or handed over exactly once.
    Counted,
}

/// How many functions a processor takes at once: some hundred microseconds of work.
pub(crate) const TOGETHER: usize = 32;

/// Whether the check follows the numbers that code makes (`rules/passed.rs`). It does so where the compiler is tested, and
/// not yet where people use it: while it was written, it refused right programs three times (decision 0120).
pub(crate) const FOLLOWS_NUMBERS: bool = cfg!(debug_assertions);

/// The mistakes in a program, by function, each in the order of its statements.
#[must_use]
pub fn verify(program: &Program, stage: Stage, cores: Cores) -> Vec<Mistake> {
    let ends = Ends::of(program);
    let panics = ends::panics(program);
    let numbers = Numbers::of(program, &ends, cores);
    let captured = Captured::of(program, &numbers);
    let kept = Kept::of(program, &numbers);
    let unnamed = Unnamed::of(program);
    let unchecked = match (stage, panics) {
        (Stage::Counted, Panics::EndCatch | Panics::EndRequest) => Unchecked::Mistake,
        (Stage::Lowered, _) | (Stage::Counted, Panics::EndProgram) => Unchecked::Allowed,
    };
    let functions: Vec<_> = (0..).map(FunctionId).zip(&program.functions).collect();
    let mistakes = cores.map(functions.chunks(TOGETHER).collect(), |part| {
        let mut mistakes = Vec::new();
        for (id, code) in part {
            let mut reporter = Reporter {
                program,
                ends: &ends,
                function: *id,
                code,
                mistakes: Vec::new(),
            };
            structure::check(&mut reporter, unchecked);
            marks::check(&mut reporter, &captured);
            kept::check(&mut reporter);
            words::check(&mut reporter, &unnamed);
            // These two know the shapes that the lowering and the simplifier make today. Nobody proved that there are
            // no others, and a right program must not be refused, so only a debug build of the compiler has them.
            if cfg!(debug_assertions) {
                emptied::check(&mut reporter);
                stops::check(&mut reporter);
            }
            handlers::check(&mut reporter, &kept);
            if FOLLOWS_NUMBERS {
                passed::check(&mut reporter, &numbers);
            }
            walk::check(&mut reporter, stage);
            mistakes.append(&mut reporter.mistakes);
        }
        mistakes
    });
    mistakes.into_iter().flatten().collect()
}

/// Whether a value that gives a stop signal must be checked by a `Stopped`: once the counts are
/// added to a program in which a panic can end less than the program (`panics.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unchecked {
    /// A missing check is a mistake.
    Mistake,
    /// The lowering leaves out checks that only a panic needs.
    Allowed,
}

/// Collects the mistakes in one function.
pub(crate) struct Reporter<'program> {
    pub(crate) program: &'program Program,
    /// The calls that never come back.
    pub(crate) ends: &'program Ends,
    pub(crate) function: FunctionId,
    pub(crate) code: &'program Function,
    pub(crate) mistakes: Vec<Mistake>,
}

impl Reporter<'_> {
    /// Adds a mistake about a local, at a statement.
    pub(crate) fn about(&mut self, local: Option<LocalId>, place: Option<Place>, what: What) {
        let local = local.map(|id| Named {
            id,
            name: self
                .local(id)
                .map_or_else(String::new, |local| local.name.clone()),
        });
        self.mistakes.push(Mistake {
            function: self.function,
            name: self.code.name.clone(),
            local,
            place,
            what,
        });
    }

    /// The class of a local, if it exists.
    pub(crate) fn class(&self, id: LocalId) -> Option<Class> {
        self.local(id).map(|local| local.class)
    }

    fn local(&self, LocalId(id): LocalId) -> Option<&Local> {
        self.code.locals.get(usize::try_from(id).ok()?)
    }

    /// Reports a local that does not exist.
    pub(crate) fn exists(&mut self, id: LocalId, place: Option<Place>) {
        if self.local(id).is_none() {
            self.about(None, place, What::NoSuchLocal(id));
        }
    }

    /// Reports a function that does not exist.
    pub(crate) fn function(&mut self, id: FunctionId, place: Place) {
        let position = usize::try_from(id.0).ok();
        if position
            .and_then(|position| self.program.functions.get(position))
            .is_none()
        {
            self.about(None, Some(place), What::NoSuchFunction(id));
        }
    }

    /// Reports a static object that does not exist.
    pub(crate) fn static_object(&mut self, id: StaticId, place: Place) {
        let position = usize::try_from(id.0).ok();
        if position
            .and_then(|position| self.program.statics.get(position))
            .is_none()
        {
            self.about(None, Some(place), What::NoSuchStatic(id));
        }
    }

    /// Reports a value outside of functions that does not exist.
    pub(crate) fn global(&mut self, id: GlobalId, place: Place) {
        if id.0 >= self.program.globals {
            self.about(None, Some(place), What::NoSuchGlobal(id));
        }
    }
}
