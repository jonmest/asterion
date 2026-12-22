//! The table of the lines, which is in every image: which function, file, and line all of the code
//! belongs to (`asterion_abi::Lines`). From it a panic finds the place of each call that has not
//! ended (MODE-42), and `Inspect` the places of tasks and of profiles (PRG-55 to PRG-57).
//!
//! Code of the standard library is in no file. Its functions and the types of new objects have
//! names only in the image of a program that can make a profile.
//!
//! Nothing reads the table before that, and the code is the same without it.

use std::collections::BTreeMap;

use asterion_abi::{Line, Place};
use asterion_mir::{Function, Program, Site, SiteId};

use super::locations::Part;
use super::machine::{Compiled, SiteLine};
use crate::problem::{self, Made, Problem};

/// The table of the lines of all functions, which start at `starts` in the image. The code ends at
/// `end`.
pub(super) fn table(
    program: &Program,
    compiled: &[Compiled],
    starts: &[u64],
    end: u64,
) -> Made<Vec<u8>> {
    let mut spots = Spots::new(&program.sites);
    let nowhere = spots.add(Spot::default())?;
    let is_profiled = program.is_profiled();
    let mut lines = Vec::new();
    for ((function, compiled), start) in program.functions.iter().zip(compiled).zip(starts) {
        let itself = match spots.of_function(compiled)? {
            Some(spot) => spot,
            None if is_profiled => spots.add(Spot::named(function))?,
            None => nowhere,
        };
        add(&mut lines, Covered::without_calls(*start, itself));
        for line in &compiled.lines {
            add(&mut lines, spots.covered(line, *start, itself)?);
        }
    }
    let mut written = Written::default();
    let mut starts = Vec::new();
    for line in lines {
        let place = written.place(&spots, line.spot, line.listed)?;
        starts.push(line_at(line.start, place)?);
    }
    let place = written.place(&spots, nowhere, Listed::No)?;
    starts.push(line_at(end, place)?);
    asterion_abi::write_lines(&starts, &written.places).ok_or(Problem::TooLarge)
}

fn line_at(start: u64, place: u32) -> Made<Line> {
    let start = u32::try_from(start).map_err(problem::too_large)?;
    Ok(Line { start, place })
}

/// Whether a panic lists a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Listed {
    Yes,
    No,
}

/// A part of the code with one place, from its start to that of the next one.
#[derive(Debug, Clone, Copy)]
struct Covered {
    start: u64,
    /// The position of its spot.
    spot: u32,
    listed: Listed,
    /// Whether it calls something. If not, it does not matter whether a panic lists it.
    has_calls: bool,
}

impl Covered {
    fn without_calls(start: u64, spot: u32) -> Covered {
        Covered {
            start,
            spot,
            listed: Listed::No,
            has_calls: false,
        }
    }
}

/// Adds the next part of the code, to the last one if both can have the same place.
fn add(lines: &mut Vec<Covered>, next: Covered) {
    // A function that starts with code at a place has nothing before it.
    lines.pop_if(|last| last.start == next.start);
    let Some(last) = lines.last_mut().filter(|last| last.spot == next.spot) else {
        lines.push(next);
        return;
    };
    if !next.has_calls || last.has_calls && last.listed == next.listed {
        return;
    }
    if last.has_calls {
        lines.push(next);
        return;
    }
    (last.listed, last.has_calls) = (next.listed, true);
}

/// A place in the program. Several sites can be the same one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Spot<'program> {
    function: &'program str,
    file: &'program str,
    line: u32,
    /// The spot that it is inside of, and whether a panic lists that.
    inside: Option<(u32, Listed)>,
}

impl<'program> Spot<'program> {
    /// A function of the standard library, with the name that the compiler gave it.
    fn named(function: &'program Function) -> Self {
        Spot {
            function: &function.name,
            ..Spot::default()
        }
    }
}

/// The spots of a program, each once.
struct Spots<'program> {
    sites: &'program [Site],
    all: Vec<Spot<'program>>,
    known: BTreeMap<Spot<'program>, u32>,
    /// The spot of each site in a function.
    of_sites: BTreeMap<(SiteId, u32), u32>,
}

impl<'program> Spots<'program> {
    fn new(sites: &'program [Site]) -> Self {
        Spots {
            sites,
            all: Vec::new(),
            known: BTreeMap::default(),
            of_sites: BTreeMap::default(),
        }
    }

    fn site(&self, id: SiteId) -> Made<&'program Site> {
        let position = usize::try_from(id.0).map_err(problem::too_large)?;
        let site = self.sites.get(position);
        site.ok_or(Problem::Broken("code at a place that does not exist"))
    }

    fn add(&mut self, spot: Spot<'program>) -> Made<u32> {
        if let Some(position) = self.known.get(&spot) {
            return Ok(*position);
        }
        let position = u32::try_from(self.all.len()).map_err(problem::too_large)?;
        self.all.push(spot);
        self.known.insert(spot, position);
        Ok(position)
    }

    /// The spot of a site in the function whose spot is `itself`. Only code that makes an object
    /// can be in no file and inside of no other place: it is inside of the function then.
    fn of_site(&mut self, id: SiteId, itself: u32) -> Made<u32> {
        if let Some(spot) = self.of_sites.get(&(id, itself)) {
            return Ok(*spot);
        }
        let site = self.site(id)?;
        let inside = match site.inside {
            Some(inside) => Some((self.of_site(inside, itself)?, listed(self.site(inside)?))),
            None if site.file.is_empty() => Some((itself, Listed::No)),
            None => None,
        };
        let spot = self.add(Spot {
            function: &site.function,
            file: &site.file,
            line: site.line,
            inside,
        })?;
        self.of_sites.insert((id, itself), spot);
        Ok(spot)
    }

    /// Where a function starts: at its first code that has a place in a file, if it has any.
    fn of_function(&mut self, compiled: &Compiled) -> Made<Option<u32>> {
        for line in &compiled.lines {
            let mut site = self.site(line.site)?;
            while let Some(inside) = site.inside {
                site = self.site(inside)?;
            }
            if !site.file.is_empty() {
                let spot = self.add(Spot {
                    function: &site.function,
                    file: &site.file,
                    line: site.line,
                    inside: None,
                })?;
                return Ok(Some(spot));
            }
        }
        Ok(None)
    }

    /// The part of the code that a line is, in a function that starts at `start`.
    fn covered(&mut self, line: &SiteLine, start: u64, itself: u32) -> Made<Covered> {
        let listed = match line.part {
            Part::Value => listed(self.site(line.site)?),
            Part::After => Listed::No,
        };
        Ok(Covered {
            start: start + u64::from(line.start),
            spot: self.of_site(line.site, itself)?,
            listed,
            has_calls: line.has_calls,
        })
    }
}

fn listed(site: &Site) -> Listed {
    if site.is_listed {
        Listed::Yes
    } else {
        Listed::No
    }
}

/// The places that are in the table.
#[derive(Default)]
struct Written<'program> {
    places: Vec<Place<'program>>,
    /// The position of each spot in `places`.
    known: BTreeMap<(u32, Listed), u32>,
}

impl<'program> Written<'program> {
    fn place(&mut self, spots: &Spots<'program>, spot: u32, listed: Listed) -> Made<u32> {
        if let Some(position) = self.known.get(&(spot, listed)) {
            return Ok(*position);
        }
        let position = usize::try_from(spot).map_err(problem::too_large)?;
        let found = spots.all.get(position);
        let found = *found.ok_or(Problem::Broken("a spot that does not exist"))?;
        let inside = match found.inside {
            Some((inside, listed)) => Some(self.place(spots, inside, listed)?),
            None => None,
        };
        let position = u32::try_from(self.places.len()).map_err(problem::too_large)?;
        self.places.push(Place {
            function: found.function,
            file: found.file,
            line: found.line,
            is_listed: listed == Listed::Yes,
            inside,
        });
        self.known.insert((spot, listed), position);
        Ok(position)
    }
}
