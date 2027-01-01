//! The loops of a block that become one, and whether they may.

use std::collections::BTreeSet;
use std::slice;

use asterion_mir::ownership;
use asterion_mir::{Block, Class, Holds, LabelId, Local, LocalId, Statement, Value};

use crate::loops::counted::{self, START};
use crate::loops::join::merge;
use crate::loops::join::pass::Joiner;
use crate::loops::join::scan::{Mark, Scan};
use crate::loops::join::stage::{self, Stage};

/// A block after some of its loops became one.
pub(super) struct Joined {
    pub(super) before: Vec<Statement>,
    pub(super) code: Vec<Statement>,
    pub(super) after: Vec<Statement>,
}

/// Loops that became one, inside of a block that is still in work.
pub(super) struct Region {
    /// The block.
    pub(super) work: Vec<Statement>,
    /// Where the first statement is that belongs to the loops. Nothing before it changed.
    pub(super) start: usize,
    /// Where the joined loop is.
    pub(super) end: usize,
    pub(super) arrays: BTreeSet<LocalId>,
    /// The arrays that went away, whose starts the code that runs again needs.
    pub(super) removed: BTreeSet<LocalId>,
    /// Statements that read an array which stays, after the joined loop that fills it.
    pub(super) setup: Vec<Statement>,
    pub(super) marks: BTreeSet<Mark>,
    /// Whether a panic has to run the loops again as they were.
    pub(super) runs_again: bool,
    /// The block that a panic leaves then.
    pub(super) again: LabelId,
    /// What asks before the joined loop whether its first array would fit.
    pub(super) asks: Vec<Statement>,
}

impl Joiner<'_> {
    /// Joins the first loops of a block that may be joined, and all loops after them that go on with their result.
    pub(super) fn first_region(&mut self, code: &[Statement]) -> Option<Joined> {
        let starts = 0..code.len();
        starts.into_iter().find_map(|start| {
            let array = self.fixed.empty_array(code, start)?;
            if self.chains.rare.contains(&array) {
                return None;
            }
            let stage = stage::find(code, start, self.fixed)
                .or_else(|| stage::find_kept(code, start, self.fixed))?;
            let first = Region {
                work: code.to_vec(),
                start,
                end: stage.filling,
                arrays: BTreeSet::new(),
                removed: BTreeSet::new(),
                setup: Vec::new(),
                marks: self.marks_of_first(code.get(stage.filling)?),
                runs_again: false,
                again: self.into.label(),
                asks: Vec::new(),
            };
            let mut region = self.with(&first, &stage)?;
            while let Some(longer) = self.longer(&region) {
                region = longer;
            }
            let arrays = region.removed.clone();
            let all = region.arrays.clone();
            // What is known is that of the start of the block again, for the statements before the loops.
            let given = self.given.clone();
            let joined = self.finished(region, code);
            self.given = given;
            let joined = joined?;
            self.chains.gone.extend(arrays);
            self.chains.merged.extend(all);
            self.chains.merges += 1;
            Some(joined)
        })
    }

    /// The region with one more loop, which reads what the joined one gives.
    fn longer(&mut self, region: &Region) -> Option<Region> {
        (0..region.end).find_map(|start| {
            let stage = stage::find(&region.work, start, self.fixed)
                .or_else(|| stage::find_kept(&region.work, start, self.fixed))?;
            (stage.filling == region.end)
                .then(|| self.with(region, &stage))
                .flatten()
        })
    }

    /// What holds for the first loop, which adds to an array.
    fn marks_of_first(&self, filling: &Statement) -> BTreeSet<Mark> {
        let mut marks = Scan::of(slice::from_ref(filling)).marks;
        if let Statement::Loop(_, Block(body)) = filling
            && counted::counted(filling, self.fixed).is_some()
            && !Scan::of(body).has(Mark::Loops)
        {
            marks.remove(&Mark::Loops);
        }
        marks
    }

    /// The region after the code of the loop that reads an array went to where the array gets its elements. `None` if
    /// somebody could see a difference.
    fn with(&mut self, region: &Region, stage: &Stage) -> Option<Region> {
        let work = &region.work;
        let (filling, reading) = (work.get(stage.filling)?, work.get(stage.reading)?);
        let between = between(work, stage);
        let marks = Self::together(region, filling, &between, reading)?;
        if stage.kept && marks.leaves {
            return None;
        }
        let mut next = Region {
            work: Vec::new(),
            start: region.start.min(stage.start),
            end: 0,
            arrays: region.arrays.clone(),
            removed: region.removed.clone(),
            setup: region.setup.clone(),
            marks: marks.all,
            runs_again: region.runs_again || marks.needs.contains(&Need::RunAgain),
            again: region.again,
            asks: region.asks.clone(),
        };
        next.arrays.insert(stage.array);
        if !stage.kept {
            next.removed.insert(stage.array);
        } else {
            let gone = work.iter().enumerate();
            let gone = gone.filter(|(at, _)| stage.gone.contains(at));
            next.setup
                .extend(gone.map(|(_, statement)| statement.clone()));
        }
        let added = &stage.added.items;
        let is_same = |(local, word): (&LocalId, &usize)| {
            added
                .get(*word)
                .is_some_and(|item| self.class(*local) == self.class(*item))
        };
        if added.is_empty() || !stage.reader.items.iter().all(is_same) {
            return None;
        }
        let counting = self.limited(region, stage)?;
        next.runs_again |= counting.runs_again;
        next.asks.extend(counting.asks);
        if next.runs_again && next.marks.contains(&Mark::FailsAloud) {
            return None;
        }
        let mut round = merge::round(reading.clone(), &stage.reader, added, &mut self.into)?;
        if marks.needs.contains(&Need::FinishFirst) {
            if !stage.added.is_last {
                return None;
            }
            let mut rest = vec![filling.clone()];
            merge::replace_push(&mut rest, stage.array, &counting.each);
            round.finish_first(&rest.pop()?, &mut self.into)?;
        }
        round.first(counting.each);
        assemble(work, stage, counting.start, round, next)
    }

    /// Whether two loops may take turns, and what they do together.
    fn together(
        region: &Region,
        filling: &Statement,
        between: &[Statement],
        reading: &Statement,
    ) -> Option<Together> {
        let Statement::Loop(label, Block(body)) = reading else {
            return None;
        };
        if !can_move(between) {
            return None;
        }
        let first = Scan::of(slice::from_ref(filling));
        let second = Scan::of(slice::from_ref(reading));
        let moved = Scan::of(between);
        let is_apart = first.is_apart_from(&second) && first.is_apart_from(&moved);
        let acts = first.has(Mark::Acts) || second.has(Mark::Acts);
        if !is_apart || acts || first.has(Mark::Leaves) {
            return None;
        }
        let mut all = region.marks.clone();
        let may_not_end = all.contains(&Mark::Fails) || all.contains(&Mark::Loops);
        // The loop itself ends, because its array does.
        let inside = Scan::of(body);
        let is_checked = first.has(Mark::Checked) || second.has(Mark::Checked);
        let leaves = second.has(Mark::Leaves) || counted::jumps_to(body, *label) > 1;
        all.extend(second.marks.iter().filter(|mark| **mark != Mark::Loops));
        all.extend(inside.has(Mark::Loops).then_some(Mark::Loops));
        let mut needs = BTreeSet::new();
        if may_not_end && second.has(Mark::Fails) || is_checked {
            needs.insert(Need::RunAgain);
        }
        if may_not_end && leaves {
            needs.insert(Need::FinishFirst);
        }
        Some(Together { all, needs, leaves })
    }

    pub(super) fn number(&mut self, name: &str) -> Option<LocalId> {
        self.into.local(Local {
            name: name.to_owned(),
            class: Class::Number,
            site: None,
            holds: Holds::Value,
        })
    }
}

/// The work of a region with the loop that now does both loops' work in it.
fn assemble(
    work: &[Statement],
    stage: &Stage,
    counting_start: Vec<Statement>,
    round: merge::Round,
    mut next: Region,
) -> Option<Region> {
    if stage.kept {
        next.work.extend_from_slice(work.get(..stage.filling)?);
    } else {
        let start = stage.start;
        next.work.extend_from_slice(work.get(..start)?);
        let prepared = work.get(start + START..stage.filling)?;
        next.work.extend_from_slice(prepared);
    }
    next.work.extend(counting_start);
    next.work.extend(between(work, stage));
    next.end = next.work.len();
    let filling = work.get(stage.filling)?.clone();
    next.work
        .push(round.put_into(filling, stage.array, stage.kept));
    next.work.extend_from_slice(work.get(stage.reading + 1..)?);
    Some(next)
}

/// What two loops do together.
struct Together {
    all: BTreeSet<Mark>,
    needs: BTreeSet<Need>,
    leaves: bool,
}

/// What a joined loop needs so that nobody notices it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Need {
    /// A panic has to run the loops again as they were.
    RunAgain,
    /// The first loop has to run to its end before the second one leaves.
    FinishFirst,
}

/// The statements between two loops that not only the array needs.
fn between(work: &[Statement], stage: &Stage) -> Vec<Statement> {
    let only_counts = |statement: &Statement| matches!(statement, Statement::Let(local, _) if stage.reader.counting.contains(local));
    let between = work.iter().enumerate().take(stage.reading);
    let between = between.skip(stage.filling + 1);
    let between =
        between.filter(|(at, statement)| !stage.gone.contains(at) && !only_counts(statement));
    between.map(|(_, statement)| statement.clone()).collect()
}

/// Whether statements can run earlier or twice, because they only prepare values for what comes after them.
pub(super) fn can_move(statements: &[Statement]) -> bool {
    let mut declared = BTreeSet::new();
    statements.iter().all(|statement| {
        if let Statement::Let(local, value) = statement {
            declared.insert(*local);
            ownership::is_pure(value) && !matches!(value, Value::Token(_))
        } else if let Statement::Declare(local) = statement {
            declared.insert(*local);
            true
        } else {
            matches!(statement, Statement::Set(local, _) if declared.contains(local))
        }
    })
}
