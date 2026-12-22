//! Notes, while a function is translated, what a debugger has to know about its code: which line
//! each part belongs to, and which variables are there.
//!
//! Each variable has a place of its own in the frame of the function, which gets every value of the
//! variable besides the register that the code uses. So a variable is never lost, and its place
//! is the same in the whole function.
//!
//! Cranelift leaves out code, or joins it with that of another line: `if a < b {` can become a part
//! of the jump after it. So each line starts with a store of its own, where a debugger can stop.

use std::collections::BTreeMap;

use asterion_mir::names::{NamedFunction, Role};
use asterion_mir::{LocalId, Site, SiteId};
use cranelift_codegen::CompiledCode;
use cranelift_codegen::ir::{SourceLoc, StackSlot, StackSlotData, StackSlotKind};
use cranelift_frontend::FunctionBuilder;

use crate::image::locations::{self, Part};
use crate::problem::{Made, Problem};

/// A part of a function in which the same variables are there. The first one is the whole function,
/// with its parameters, and each of the others adds one variable to the one around it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Scope {
    /// The position of the scope around it.
    pub(super) around: Option<usize>,
    /// The position of the variable that it adds.
    pub(super) variable: Option<usize>,
}

/// What Cranelift carries with an instruction, as the position in a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Mark {
    /// The number of its place, as in a program without a debugger.
    location: Option<u32>,
    scope: usize,
    /// Whether another round of a loop starts with it.
    is_round: bool,
}

/// What goes before a further round of a loop.
pub(crate) struct NextRound {
    pub(crate) number: SourceLoc,
    pub(crate) slot: StackSlot,
}

/// The notes about a function that is translated.
pub(crate) struct Watch<'program> {
    named: Option<&'program NamedFunction>,
    slots: BTreeMap<LocalId, StackSlot>,
    scopes: Vec<Scope>,
    /// The scope of the code that is translated.
    current: usize,
    /// The places of the program, for the lines.
    sites: &'program [Site],
    /// The line that the code is in, once it has code of its own.
    line: Option<u32>,
    /// What the store at the start of a line changes. Nothing reads it.
    mark_slot: StackSlot,
    /// For each loop around the code, the place of its first code, once there is some.
    loops: Vec<Option<u32>>,
    marks: Vec<Mark>,
    known: BTreeMap<Mark, u32>,
}

impl<'program> Watch<'program> {
    /// Gives each variable of a function its place in the frame.
    pub(crate) fn new(
        named: Option<&'program NamedFunction>,
        sites: &'program [Site],
        builder: &mut FunctionBuilder<'_>,
    ) -> Self {
        let mut slot = || {
            let place = StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3);
            builder.create_sized_stack_slot(place)
        };
        let mut slots = BTreeMap::new();
        let variables = named.map(|named| &named.variables[..]);
        for variable in variables.unwrap_or_default() {
            slots.entry(variable.local).or_insert_with(&mut slot);
        }
        Watch {
            named,
            slots,
            scopes: vec![Scope {
                around: None,
                variable: None,
            }],
            current: 0,
            sites,
            line: None,
            mark_slot: slot(),
            loops: Vec::new(),
            marks: Vec::new(),
            known: BTreeMap::new(),
        }
    }

    /// The places of all variables, which have no value before the function starts.
    pub(crate) fn slots(&self) -> Vec<StackSlot> {
        self.slots.values().copied().collect()
    }

    /// The place of the variable in a local, if there is one.
    pub(crate) fn slot(&self, local: LocalId) -> Option<StackSlot> {
        self.slots.get(&local).copied()
    }

    pub(crate) fn scope(&self) -> usize {
        self.current
    }

    /// Goes back to a scope, at the end of a block.
    pub(crate) fn leave_to(&mut self, scope: usize) {
        self.current = scope;
    }

    /// After a local got its first value: from here to the end of the block, its variables are
    /// there. The parameters are there from the start.
    pub(crate) fn given(&mut self, local: LocalId) {
        let variables = self.named.map(|named| &named.variables[..]);
        let variables = variables.unwrap_or_default().iter().enumerate();
        for (position, variable) in variables {
            if variable.local == local && variable.role == Role::Inside {
                self.scopes.push(Scope {
                    around: Some(self.current),
                    variable: Some(position),
                });
                self.current = self.scopes.len() - 1;
            }
        }
    }

    /// Says that the code of a loop starts here.
    pub(crate) fn start_loop(&mut self) {
        self.loops.push(None);
    }

    /// Ends a loop. Gives back what goes before each further round, so that a step stops at the line
    /// of the loop again: the number of its place, and the place in the frame for a store.
    pub(crate) fn end_loop(&mut self) -> NextRound {
        let location = self.loops.pop().flatten();
        self.line = None;
        NextRound {
            number: self.number(Mark {
                location,
                scope: self.current,
                is_round: true,
            }),
            slot: self.mark_slot,
        }
    }

    /// If the code at a place starts a line, the place in the frame for the store that every line
    /// starts with.
    pub(crate) fn starts_line(&mut self, location: SourceLoc) -> Option<StackSlot> {
        let line = match locations::read(location) {
            Some((site, Part::Value)) => line_of(self.sites, site),
            Some((_, Part::After)) | None => None,
        };
        if line.is_none() || line == self.line {
            return None;
        }
        self.line = line;
        Some(self.mark_slot)
    }

    /// The number for Cranelift of code at a place in the current scope.
    pub(crate) fn mark(&mut self, location: SourceLoc) -> SourceLoc {
        let is_value = matches!(locations::read(location), Some((_, Part::Value)));
        let location = (!location.is_default()).then(|| location.bits());
        if is_value {
            for first in &mut self.loops {
                *first = first.or(location);
            }
        }
        self.number(Mark {
            location,
            scope: self.current,
            is_round: false,
        })
    }

    fn number(&mut self, mark: Mark) -> SourceLoc {
        if let Some(position) = self.known.get(&mark) {
            return SourceLoc::new(*position);
        }
        let Ok(position) = u32::try_from(self.marks.len()) else {
            return SourceLoc::default();
        };
        self.marks.push(mark);
        self.known.insert(mark, position);
        SourceLoc::new(position)
    }

    pub(crate) fn finish(self) -> Watched {
        Watched {
            slots: self.slots,
            scopes: self.scopes,
            marks: self.marks,
        }
    }
}

/// The notes about a function after it was translated.
#[derive(Default)]
pub(crate) struct Watched {
    pub(super) slots: BTreeMap<LocalId, StackSlot>,
    pub(super) scopes: Vec<Scope>,
    marks: Vec<Mark>,
}

impl Watched {
    /// The place that the number of code stands for, as in a program without a debugger.
    pub(crate) fn place(&self, number: SourceLoc) -> Option<(SiteId, Part)> {
        locations::read(SourceLoc::new(self.mark(number)?.location?))
    }

    /// The scope of the code with this number, and whether another round of a loop starts with it.
    pub(super) fn scope(&self, number: SourceLoc) -> Option<(usize, bool)> {
        let mark = self.mark(number)?;
        Some((mark.scope, mark.is_round))
    }

    fn mark(&self, number: SourceLoc) -> Option<Mark> {
        if number.is_default() {
            return None;
        }
        let position = usize::try_from(number.bits()).ok()?;
        self.marks.get(position).copied()
    }
}

/// The line of a site. Code that makes an object is in the line of the code around it.
pub(super) fn line_of(sites: &[Site], site: SiteId) -> Option<u32> {
    let mut site = sites.get(usize::try_from(site.0).ok()?)?;
    while site.file.is_empty() {
        let inside = site.inside?;
        site = sites.get(usize::try_from(inside.0).ok()?)?;
    }
    Some(site.line)
}

/// Where a place in the frame is, from the address in the frame pointer.
pub(super) fn offset(code: &CompiledCode, slot: StackSlot) -> Made<i64> {
    let layout = code.buffer.frame_layout();
    let layout = layout.ok_or(Problem::Broken("a frame without a layout"))?;
    let from_bottom = layout.stackslots.get(slot);
    let from_bottom = from_bottom.ok_or(Problem::Broken("a place outside of the frame"))?;
    Ok(i64::from(from_bottom.offset) - i64::from(layout.frame_to_fp_offset))
}
