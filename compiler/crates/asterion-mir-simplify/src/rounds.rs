//! The order in which the functions of a program get simpler.

use std::collections::BTreeMap;
use std::mem;

use asterion_abi::Kind;
use asterion_mir::ends;
use asterion_mir::{Program, Static, StaticId};

use crate::inline::Inliner;
use crate::passes::{early, run};
use crate::sites::Sites;
use crate::{inline, order, reached};

/// How often the code of others comes to a function: what a closure or a handler is can be known only after the
/// functions that make it came.
const ROUNDS: usize = 4;

/// Makes a program simpler. It does the same as before, also in the calls that a panic lists.
#[must_use]
pub fn simplify(mut program: Program) -> Program {
    let Some(blank) = blank(&mut program.statics) else {
        return program;
    };
    let panics = ends::panics(&program);
    let mut sites = Sites::new(mem::take(&mut program.sites));
    let mut bodies = BTreeMap::new();
    // What a function calls comes first, so that it is as simple as it gets when it comes to the call.
    for id in order::callees_first(&program) {
        let position = usize::try_from(id.0).ok();
        let Some(function) = position.and_then(|position| program.functions.get_mut(position))
        else {
            continue;
        };
        let mut inliner = Inliner {
            bodies: &bodies,
            sites: &mut sites,
            statics: &program.statics,
            panics,
        };
        for _ in 0..ROUNDS {
            let has_changed = inliner.inline(function);
            run::until_nothing_changes(function, &program.statics, blank);
            if !has_changed {
                break;
            }
        }
        early::read_first(function);
        reached::only_used_locals(function);
        if let Some(body) = inline::body_of(function, id) {
            bodies.insert(id, body);
        }
    }
    program.sites = sites.all;
    reached::only_reached(&mut program);
    program
}

/// The object without fields that is a part of the program.
fn blank(statics: &mut Vec<Static>) -> Option<StaticId> {
    let blank = Static::Object {
        kind: Kind::Fields,
        tag: 0,
        fields: Vec::new(),
    };
    let found = statics.iter().position(|object| *object == blank);
    let position = found.unwrap_or(statics.len());
    if found.is_none() {
        statics.push(blank);
    }
    u32::try_from(position).ok().map(StaticId)
}
