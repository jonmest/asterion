//! The table of the calls, from which a panic finds the function, the file, and the line of each
//! call that has not ended (MODE-42, see `asterion_abi::Calls`). It has only the calls with a place
//! in the code of the program, so the frames of the standard library are not in the list of a
//! panic. Nothing reads the table before a panic, and the code is the same without it.

use std::collections::BTreeMap;

use asterion_abi::{Call, CallPlace};
use asterion_mir::{Program, Site, SiteId};

use super::machine::Compiled;
use crate::problem::{self, Made, Problem};

/// The table of the calls in all functions, which start at `starts` in the image.
pub(super) fn table(program: &Program, compiled: &[Compiled], starts: &[u64]) -> Made<Vec<u8>> {
    let mut used = Used {
        sites: &program.sites,
        places: Vec::new(),
        known: BTreeMap::default(),
    };
    let mut calls = Vec::new();
    for (function, start) in compiled.iter().zip(starts) {
        for call in &function.calls {
            let after = u32::try_from(start + u64::from(call.after)).map_err(problem::too_large)?;
            let place = used.place(call.site)?;
            calls.push(Call { after, place });
        }
    }
    calls.sort_unstable();
    asterion_abi::write_calls(&calls, &used.places).ok_or(Problem::TooLarge)
}

/// The places that calls have. The program knows more of them, such as those of calculations that
/// cannot panic.
struct Used<'program> {
    sites: &'program [Site],
    places: Vec<CallPlace<'program>>,
    /// The position of each site in `places`.
    known: BTreeMap<SiteId, u32>,
}

impl Used<'_> {
    /// The position of the place of a call, and of the calls that its function was copied into.
    fn place(&mut self, id: SiteId) -> Made<u32> {
        if let Some(position) = self.known.get(&id) {
            return Ok(*position);
        }
        let position = usize::try_from(id.0).map_err(problem::too_large)?;
        let site = self.sites.get(position);
        let site = site.ok_or(Problem::Broken("a call at a place that does not exist"))?;
        let inside = site.inside.map(|site| self.place(site)).transpose()?;
        let position = u32::try_from(self.places.len()).map_err(problem::too_large)?;
        self.places.push(CallPlace {
            function: &site.function,
            file: &site.file,
            line: site.line,
            inside,
        });
        self.known.insert(id, position);
        Ok(position)
    }
}
