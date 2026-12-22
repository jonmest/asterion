//! The machine code of a function, as far as a debugger has to know it.

use std::collections::BTreeMap;

use asterion_mir::{LocalId, Site};
use cranelift_codegen::CompiledCode;
use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_codegen::isa::unwind::UnwindInst;

use super::watch::{self, Scope, Watched, line_of};
use crate::image::locations::Part;
use crate::problem::{self, Made, Problem};

/// What a debugger has to know about the machine code of a function.
pub(crate) struct Code {
    /// The parts of the code that have a place or variables, in their order.
    pub(super) parts: Vec<CodePart>,
    /// The scopes of the function.
    pub(super) scopes: Vec<Scope>,
    /// Where each variable is, from the address in the frame pointer.
    pub(super) offsets: BTreeMap<LocalId, i64>,
    /// How the code makes its frame.
    pub(super) frame: Vec<FrameMade>,
}

/// A step in which a function makes its frame, and where the code after it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FrameMade {
    pub(super) after: u32,
    pub(super) step: FrameStep,
}

/// What a step does to the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FrameStep {
    /// The address that it comes back to and the frame of the caller are on the stack, which now
    /// has this many bytes more than before the call.
    Pushed { size: u32 },
    /// The frame starts at the end of the stack.
    Framed,
    /// A register of the caller, by its number in DWARF, is this many bytes below the end of the
    /// frame of the caller.
    Saved { register: u16, below: u32 },
}

/// What a part of the code does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Does {
    /// It computes what the code in its line says.
    Compute,
    /// The same, at the start of a round of a loop.
    StartRound,
    /// It has no line of its own, such as code that lets go of a value.
    CleanUp,
}

/// A part of the code of a function.
#[derive(Debug, Clone, Copy)]
pub(super) struct CodePart {
    /// Where it starts and ends, from the start of the function.
    pub(super) start: u32,
    pub(super) end: u32,
    /// Its line, if it has one.
    pub(super) line: Option<u32>,
    pub(super) does: Does,
    pub(super) scope: usize,
}

impl Code {
    /// What there is to know about code that starts after `lead` bytes.
    pub(crate) fn new(
        watched: Watched,
        sites: &[Site],
        code: &CompiledCode,
        lead: u32,
        isa: &OwnedTargetIsa,
    ) -> Made<Code> {
        let mut parts = Vec::new();
        for range in code.buffer.get_srclocs_sorted() {
            let Some((scope, is_round)) = watched.scope(range.loc) else {
                continue;
            };
            let place = watched.place(range.loc);
            parts.push(CodePart {
                start: range.start + lead,
                end: range.end + lead,
                line: place.and_then(|(site, _)| line_of(sites, site)),
                does: match place {
                    Some((_, Part::Value)) if is_round => Does::StartRound,
                    Some((_, Part::Value)) => Does::Compute,
                    Some((_, Part::After)) | None => Does::CleanUp,
                },
                scope,
            });
        }
        let mut offsets = BTreeMap::new();
        for (local, slot) in &watched.slots {
            offsets.insert(*local, watch::offset(code, *slot)?);
        }
        Ok(Code {
            parts,
            scopes: watched.scopes,
            offsets,
            frame: frame_of(code, lead, isa)?,
        })
    }

    /// Where the code of a scope is, and of those inside of it, from the start of the function.
    pub(super) fn ranges(&self, scope: usize) -> Vec<(u32, u32)> {
        let mut ranges: Vec<(u32, u32)> = Vec::new();
        for part in &self.parts {
            if part.start == part.end || !self.is_inside(part.scope, scope) {
                continue;
            }
            match ranges.last_mut() {
                Some((_, end)) if *end == part.start => *end = part.end,
                _ => ranges.push((part.start, part.end)),
            }
        }
        ranges
    }

    /// Whether a scope is another one, or inside of it.
    pub(super) fn is_inside(&self, scope: usize, outer: usize) -> bool {
        let mut at = Some(scope);
        while let Some(scope) = at {
            if scope == outer {
                return true;
            }
            at = self.scopes.get(scope).and_then(|scope| scope.around);
        }
        false
    }
}

/// How code that starts after `lead` bytes makes its frame.
fn frame_of(code: &CompiledCode, lead: u32, isa: &OwnedTargetIsa) -> Made<Vec<FrameMade>> {
    let mut steps = Vec::new();
    // How far the registers that the function saves are below the frame of the caller.
    let mut below = 0;
    for (at, step) in &code.buffer.unwind_info {
        let step = match step {
            UnwindInst::PushFrameRegs {
                offset_upward_to_caller_sp,
            } => FrameStep::Pushed {
                size: *offset_upward_to_caller_sp,
            },
            UnwindInst::DefineNewFrame {
                offset_upward_to_caller_sp,
                offset_downward_to_clobbers,
            } => {
                below = offset_upward_to_caller_sp + offset_downward_to_clobbers;
                FrameStep::Framed
            }
            UnwindInst::SaveReg {
                clobber_offset,
                reg,
            } => {
                let register = isa.map_regalloc_reg_to_dwarf((*reg).into());
                FrameStep::Saved {
                    register: register.map_err(|_| Problem::Broken("a register"))?,
                    below: below.saturating_sub(*clobber_offset),
                }
            }
            UnwindInst::StackAlloc { .. }
            | UnwindInst::RegStackOffset { .. }
            | UnwindInst::Aarch64SetPointerAuth { .. } => continue,
        };
        steps.push(FrameMade {
            after: at + lead,
            step,
        });
    }
    Ok(steps)
}

/// The size of code as a number of DWARF.
pub(super) fn size_of(bytes: &[u8]) -> Made<u32> {
    u32::try_from(bytes.len()).map_err(problem::too_large)
}
