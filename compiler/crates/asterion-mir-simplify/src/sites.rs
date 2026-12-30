//! The places of code that comes to the place of a call, for the calls that a panic lists (MODE-42).

use std::collections::BTreeMap;

use asterion_mir::change;
use asterion_mir::{Block, Site, SiteId, Statement};

/// The places of the code of a program. Each is there once.
pub(crate) struct Sites {
    pub(crate) all: Vec<Site>,
    known: BTreeMap<Site, SiteId>,
}

impl Sites {
    pub(crate) fn new(all: Vec<Site>) -> Self {
        let numbers = (0..).map(SiteId);
        let known = all.iter().cloned().zip(numbers).collect();
        Self { all, known }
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

    /// The place `site` of a function that was copied to the call at `outer`. Code without a place of its own, as
    /// that of the standard library, is at the call.
    pub(crate) fn copied(&mut self, site: Option<SiteId>, outer: Option<SiteId>) -> Option<SiteId> {
        let Some(site) = site else {
            return outer;
        };
        let position = usize::try_from(site.0).ok()?;
        let mut copied = self.all.get(position)?.clone();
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
