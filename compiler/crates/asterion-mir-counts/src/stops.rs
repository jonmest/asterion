//! The walk over the code that runs when a call stops: it lets go of what only the code after the call needs.

use std::mem;

use asterion_mir::ownership;
use asterion_mir::{Block, LocalId, Statement};

use crate::counts::Counter;
use crate::live::Live;
use crate::output::{self, Backwards};

/// A value whose stop signal the `Stopped` after it checks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Checked {
    pub(crate) local: LocalId,
}

impl Counter<'_> {
    /// The local of the last value that gives a stop signal, and whether the call comes back.
    fn given_by(&self, before: &[Statement]) -> Option<(LocalId, bool)> {
        before.iter().rev().find_map(|statement| {
            if let Statement::Let(local, value) = statement
                && ownership::gives_signal(value)
            {
                Some((*local, !self.ends.never_returns(value)))
            } else {
                None
            }
        })
    }

    /// The code of a `Stopped`, if `live` is needed after it.
    fn stopped_code(&mut self, then: &Block, live: &Live) -> (Block, Live) {
        let alone = self.alone.clone();
        let (counted, stopped) = self.block(then, live.clone());
        if then.0.last().is_some_and(output::leaves) {
            return (counted, stopped);
        }
        // It goes on with the same code, so what only it needs is let go of there, for both.
        let mut both = live.clone();
        for only in stopped.owners_without(live, self.about) {
            both.add(only, self.about);
        }
        self.alone = alone;
        self.block(then, both)
    }

    /// `Stopped`, after the value in `before` whose stop signal it checks.
    pub(crate) fn stopped(
        &mut self,
        statement: &Statement,
        before: &[Statement],
        live: &mut Live,
        output: &mut Backwards,
    ) {
        let Statement::Stopped {
            value,
            signal,
            then,
        } = statement
        else {
            return;
        };
        let given = self.given_by(before);
        let (then, mut stopped) = self.stopped_code(then, live);
        let mut after = match given {
            Some((_, false)) => Live::default(),
            Some((_, true)) | None => mem::take(live),
        };
        if let Some((local, comes_back)) = given {
            self.checked = Some(Checked { local });
            if comes_back && self.about.is_owner(local) && !after.needs(local) {
                output.push(Statement::Drop(local));
            }
            let gone = stopped.owners_without(&after, self.about).into_iter().rev();
            let gone = gone.filter(|gone| comes_back && *gone != local);
            for gone in gone {
                output.push(Statement::Drop(gone));
            }
            // It has no value there.
            stopped.remove(local, self.about);
        }
        let there = {
            let mut there = after.clone();
            if let Some((local, _)) = given {
                there.remove(local, self.about);
            }
            there
        };
        let then = self.beginning(then, &there, &stopped);
        after.join(&stopped, self.about);
        *live = after;
        output.push(Statement::Stopped {
            value: *value,
            signal: *signal,
            then,
        });
    }
}
