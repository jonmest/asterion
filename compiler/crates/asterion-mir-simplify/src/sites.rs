//! The places of code that comes to the place of a call, for the calls that a panic lists (MODE-42).
//!
//! Several groups of functions get simpler at the same time. So that the number of a new place does not depend on who
//! is faster, each group has numbers of its own, and the places get their last ones at the end, in the order of the
//! groups.

use std::collections::BTreeMap;

use asterion_mir::change;
use asterion_mir::{Block, Function, Site, SiteId, Statement};

/// The places that the code of a program had before it got simpler. Each is there once.
pub(crate) struct Sites {
    all: Vec<Site>,
    known: BTreeMap<Site, SiteId>,
    rooms: Rooms,
}

impl Sites {
    pub(crate) fn new(all: Vec<Site>, groups: usize) -> Self {
        let numbers = (0..).map(SiteId);
        let known = all.iter().cloned().zip(numbers).collect();
        let most = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
        let rooms = Rooms {
            before: all.len(),
            size: most.saturating_sub(all.len()) / groups.max(1),
        };
        Self { all, known, rooms }
    }

    /// The number of a place, or `None` if there are too many.
    fn add(&mut self, site: Site) -> Option<SiteId> {
        if let Some(id) = self.known.get(&site) {
            return Some(*id);
        }
        let id = SiteId(u32::try_from(self.all.len()).ok()?);
        self.all.push(site.clone());
        self.known.insert(site, id);
        Some(id)
    }

    /// The places with those that each group added, and the numbers that these have then.
    pub(crate) fn join(mut self, new: Vec<Vec<Site>>) -> (Vec<Site>, Numbers) {
        let mut numbers = Numbers {
            rooms: self.rooms,
            of_groups: Vec::new(),
        };
        for sites in new {
            numbers.of_groups.push(Vec::new());
            for mut site in sites {
                // The place around another one is in the same group before it, or in an earlier group.
                numbers.put_into(&mut site.inside);
                let id = self.add(site);
                if let Some(own) = numbers.of_groups.last_mut() {
                    own.push(id);
                }
            }
        }
        (self.all, numbers)
    }
}

/// The numbers that each group can give to its places.
#[derive(Clone, Copy)]
struct Rooms {
    /// How many places there were before.
    before: usize,
    /// How many each group can add.
    size: usize,
}

/// A place that a group added.
struct New {
    group: usize,
    position: usize,
}

impl Rooms {
    /// Whose place it is, if it is a new one.
    fn new_one(self, SiteId(id): SiteId) -> Option<New> {
        let new = usize::try_from(id).ok()?.checked_sub(self.before)?;
        Some(New {
            group: new.checked_div(self.size)?,
            position: new.checked_rem(self.size)?,
        })
    }

    /// The number of a new place. `None` if the group has too many.
    fn number(self, New { group, position }: New) -> Option<SiteId> {
        if position >= self.size {
            return None;
        }
        let id = self.before + group.checked_mul(self.size)? + position;
        u32::try_from(id).ok().map(SiteId)
    }
}

/// The last numbers of the places that the groups added.
pub(crate) struct Numbers {
    rooms: Rooms,
    of_groups: Vec<Vec<Option<SiteId>>>,
}

impl Numbers {
    fn put_into(&self, site: &mut Option<SiteId>) {
        if let Some(New { group, position }) = site.and_then(|site| self.rooms.new_one(site)) {
            let numbers = self.of_groups.get(group);
            *site = numbers.and_then(|numbers| numbers.get(position).copied()?);
        }
    }

    pub(crate) fn put_into_function(&self, function: &mut Function) {
        for local in &mut function.locals {
            self.put_into(&mut local.site);
        }
        self.put_into_panics(&mut function.body);
    }

    fn put_into_panics(&self, Block(statements): &mut Block) {
        for statement in statements {
            if let Statement::Panic(_, site) = statement {
                self.put_into(site);
            }
            for inner in change::inner_blocks(statement) {
                self.put_into_panics(inner);
            }
        }
    }
}

/// The places that a group of functions adds.
pub(crate) struct Added<'program> {
    before: &'program Sites,
    group: usize,
    /// The places that each other group added.
    others: &'program dyn Fn(usize) -> Option<&'program [Site]>,
    new: Vec<Site>,
    known: BTreeMap<Site, SiteId>,
}

impl<'program> Added<'program> {
    pub(crate) fn new(
        before: &'program Sites,
        group: usize,
        others: &'program dyn Fn(usize) -> Option<&'program [Site]>,
    ) -> Self {
        Self {
            before,
            group,
            others,
            new: Vec::new(),
            known: BTreeMap::new(),
        }
    }

    pub(crate) fn finish(self) -> Vec<Site> {
        self.new
    }

    fn get(&self, site: SiteId) -> Option<&Site> {
        match self.before.rooms.new_one(site) {
            None => self.before.all.get(usize::try_from(site.0).ok()?),
            Some(New { group, position }) if group == self.group => self.new.get(position),
            Some(New { group, position }) => (self.others)(group)?.get(position),
        }
    }

    /// The number of a place, or `None` if there are too many.
    fn add(&mut self, site: Site) -> Option<SiteId> {
        let known = self.before.known.get(&site);
        if let Some(id) = known.or_else(|| self.known.get(&site)) {
            return Some(*id);
        }
        let id = self.before.rooms.number(New {
            group: self.group,
            position: self.new.len(),
        })?;
        self.new.push(site.clone());
        self.known.insert(site, id);
        Some(id)
    }

    /// The place `site` of a function that was copied to the call at `outer`. Code without a place of its own, as
    /// that of the standard library, is at the call.
    pub(crate) fn copied(&mut self, site: Option<SiteId>, outer: Option<SiteId>) -> Option<SiteId> {
        let Some(site) = site else {
            return outer;
        };
        let mut copied = self.get(site)?.clone();
        // Code that makes an object has a place around it before it is copied, and so has code that was copied.
        copied.inside = self.copied(copied.inside, outer);
        self.add(copied)
    }

    /// Gives the panics of a function that was copied to the call at `outer` their places.
    pub(crate) fn of_panics(&mut self, Block(statements): &mut Block, outer: Option<SiteId>) {
        for statement in statements {
            if let Statement::Panic(_, site) = statement {
                *site = self.copied(*site, outer);
            }
            for inner in change::inner_blocks(statement) {
                self.of_panics(inner, outer);
            }
        }
    }
}
