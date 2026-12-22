//! Two tables of the places of the code. The one of the calls is in every image: from it a panic
//! finds the function, the file, and the line of each call that has not ended (MODE-42, see
//! `asterion_abi::Calls`). It has only the calls with a place in the code of the program, so the
//! frames of the standard library are not in the list of a panic. The one of the lines is only in
//! the image of a program that can make a profile (PRG-56, PRG-57): it says for all of the code
//! where it is, and names the functions of the standard library and the types of new objects too.
//!
//! Nothing reads the tables before a panic or a profile, and the code is the same without them.

use std::collections::BTreeMap;

use asterion_abi::{Call, CallPlace};
use asterion_mir::{Function, Program, Site, SiteId};

use super::machine::Compiled;
use crate::problem::{self, Made, Problem};

/// The table of the calls in all functions, which start at `starts` in the image.
pub(super) fn table(program: &Program, compiled: &[Compiled], starts: &[u64]) -> Made<Vec<u8>> {
    let mut used = Used::new(&program.sites);
    let mut calls = Vec::new();
    for (function, start) in compiled.iter().zip(starts) {
        for call in &function.calls {
            let after = u32::try_from(start + u64::from(call.after)).map_err(problem::too_large)?;
            if let Some(place) = used.place_of_call(call.site)? {
                calls.push(Call { after, place });
            }
        }
    }
    calls.sort_unstable();
    asterion_abi::write_calls(&calls, &used.places).ok_or(Problem::TooLarge)
}

/// The table of the lines of all functions, which start at `starts` in the image. Empty if the
/// program cannot make a profile.
pub(super) fn lines(program: &Program, compiled: &[Compiled], starts: &[u64]) -> Made<Vec<u8>> {
    if !program.is_profiled() {
        return Ok(Vec::new());
    }
    let mut used = Used::new(&program.sites);
    let mut lines: Vec<Call> = Vec::new();
    let functions = program.functions.iter().zip(compiled);
    for ((function, compiled), start) in functions.zip(starts) {
        let itself = used.function(function, compiled)?;
        // Where code without a place starts, code with one can start as well: that one counts.
        let mut found = BTreeMap::from([(0, itself)]);
        for line in &compiled.lines {
            found.insert(line.start, used.place(line.site, Some(itself))?);
            found.entry(line.end).or_insert(itself);
        }
        for (at, place) in found {
            let after = u32::try_from(start + u64::from(at)).map_err(problem::too_large)?;
            if lines.last().is_none_or(|last| last.place != place) {
                lines.push(Call { after, place });
            }
        }
    }
    asterion_abi::write_calls(&lines, &used.places).ok_or(Problem::TooLarge)
}

/// The places that a table has. The program knows more of them, such as those of calculations that
/// cannot panic.
struct Used<'program> {
    sites: &'program [Site],
    places: Vec<CallPlace<'program>>,
    /// The position of each site in `places`, with the place around it.
    known: BTreeMap<(SiteId, Option<u32>), u32>,
}

impl<'program> Used<'program> {
    fn new(sites: &'program [Site]) -> Self {
        Used {
            sites,
            places: Vec::new(),
            known: BTreeMap::default(),
        }
    }

    fn site(&self, id: SiteId) -> Made<&'program Site> {
        let position = usize::try_from(id.0).map_err(problem::too_large)?;
        let site = self.sites.get(position);
        site.ok_or(Problem::Broken("a call at a place that does not exist"))
    }

    /// The position of the place of a call, or `None` for code that makes an object and has no
    /// other place.
    fn place_of_call(&mut self, id: SiteId) -> Made<Option<u32>> {
        let site = self.site(id)?;
        match site.inside {
            _ if !site.file.is_empty() => self.place(id, None).map(Some),
            Some(inside) => self.place_of_call(inside),
            None => Ok(None),
        }
    }

    /// The position of a place, and of the calls that its function was copied into. Code that makes
    /// an object and has no other place is in the function `itself`.
    fn place(&mut self, id: SiteId, itself: Option<u32>) -> Made<u32> {
        if let Some(position) = self.known.get(&(id, itself)) {
            return Ok(*position);
        }
        let site = self.site(id)?;
        let inside = match site.inside {
            Some(inside) => Some(self.place(inside, itself)?),
            None => itself.filter(|_| site.file.is_empty()),
        };
        let position = self.add(CallPlace {
            function: &site.function,
            file: &site.file,
            line: site.line,
            inside,
        })?;
        self.known.insert((id, itself), position);
        Ok(position)
    }

    /// The position of the place of a whole function: with the name and file that its lines have,
    /// or with the name that the compiler gave it, as for one of the standard library.
    fn function(&mut self, function: &'program Function, compiled: &Compiled) -> Made<u32> {
        let mut place = CallPlace {
            function: &function.name,
            file: "",
            line: 0,
            inside: None,
        };
        for line in &compiled.lines {
            let mut site = self.site(line.site)?;
            while let Some(inside) = site.inside {
                site = self.site(inside)?;
            }
            if !site.file.is_empty() {
                (place.function, place.file) = (&site.function, &site.file);
                break;
            }
        }
        self.add(place)
    }

    fn add(&mut self, place: CallPlace<'program>) -> Made<u32> {
        let position = u32::try_from(self.places.len()).map_err(problem::too_large)?;
        self.places.push(place);
        Ok(position)
    }
}
