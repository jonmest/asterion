//! How the ways out of a long function share what they let go of.
//!
//! Two ways out share code easily if the list of the one is the end of the list of the other. In a
//! function that reads a thousand values and then turns each into something else, no two lists are like
//! that: each way out lets go of the results so far and of the values that are left. That made code
//! which grows with the square of the function. But each local is in the lists of a run of ways out, one
//! after the other. So this puts the ways out below a tree of two branches each, and lets go of a local
//! where the tree covers its run with the fewest places. A way out goes from its place up to the root.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_mir::LocalId;

/// How many blocks the simple way of sharing may have in any function.
const FEW: usize = 1000;

/// How much smaller the tree has to be than that.
const SMALLER: usize = 4;

/// The places of a tree of ways out.
#[derive(Debug, Default)]
pub(super) struct Tree {
    pub(super) places: Vec<Place>,
    /// The place where each way out begins, or `None` if it lets go of nothing.
    pub(super) starts: Vec<Option<usize>>,
}

/// A part of some ways out.
#[derive(Debug)]
pub(super) struct Place {
    /// What it lets go of.
    pub(super) locals: Vec<LocalId>,
    /// The place after it, or `None` if the function ends then.
    pub(super) next: Option<usize>,
}

/// The tree for these lists, which are in the order of the code, if it makes much less code than sharing
/// the ends of the lists.
pub(super) fn tree(lists: &[Vec<LocalId>]) -> Option<Tree> {
    let simple = ends(lists);
    if simple <= FEW || lists.iter().any(|list| has_twice(list)) {
        return None;
    }
    let tree = made(lists);
    let size: usize = tree.places.iter().map(|place| place.locals.len()).sum();
    (size.saturating_mul(SMALLER) < simple).then_some(tree)
}

/// How many different ends the lists have.
fn ends(lists: &[Vec<LocalId>]) -> usize {
    // Each end is its first local and the number of the end after that.
    let mut numbers: BTreeMap<(LocalId, usize), usize> = BTreeMap::new();
    for list in lists {
        let mut end = 0;
        for local in list.iter().rev() {
            let next = numbers.len() + 1;
            end = *numbers.entry((*local, end)).or_insert(next);
        }
    }
    numbers.len()
}

fn has_twice(list: &[LocalId]) -> bool {
    let all: BTreeSet<LocalId> = list.iter().copied().collect();
    all.len() != list.len()
}

fn made(lists: &[Vec<LocalId>]) -> Tree {
    // The place 1 is the root, and 2n and 2n + 1 are below n. The last ones are the ways out.
    let leaves = lists.len().next_power_of_two();
    let mut covered: BTreeMap<usize, Vec<LocalId>> = BTreeMap::new();
    for Run { local, first, end } in runs(lists) {
        let (mut first, mut end) = (first + leaves, end + leaves);
        while first < end {
            if first % 2 == 1 {
                covered.entry(first).or_default().push(local);
                first += 1;
            }
            if end % 2 == 1 {
                end -= 1;
                covered.entry(end).or_default().push(local);
            }
            first /= 2;
            end /= 2;
        }
    }
    let numbers: BTreeMap<usize, usize> = covered.keys().copied().zip(0..).collect();
    // The first place with something in it, from this one up to the root.
    let from = |mut place: usize| {
        while place > 0 {
            if let Some(number) = numbers.get(&place) {
                return Some(*number);
            }
            place /= 2;
        }
        None
    };
    let starts = (0..lists.len()).map(|way| from(way + leaves)).collect();
    let places = covered.into_iter().map(|(place, locals)| Place {
        locals,
        next: from(place / 2),
    });
    Tree {
        places: places.collect(),
        starts,
    }
}

/// Ways out after each other that let go of a local.
struct Run {
    local: LocalId,
    first: usize,
    /// The one after the last.
    end: usize,
}

fn runs(lists: &[Vec<LocalId>]) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut open: BTreeMap<LocalId, Run> = BTreeMap::new();
    for (way, list) in lists.iter().enumerate() {
        for local in list {
            let begun = Run {
                local: *local,
                first: way,
                end: way,
            };
            let run = open.entry(*local).or_insert(begun);
            if run.end < way {
                let begun = Run {
                    local: *local,
                    first: way,
                    end: way,
                };
                runs.push(mem::replace(run, begun));
            }
            run.end = way + 1;
        }
    }
    runs.extend(open.into_values());
    runs
}

#[cfg(test)]
mod tests {
    use asterion_mir::LocalId;

    use super::{Tree, made, tree};

    /// What each way out lets go of in the tree, sorted.
    fn dropped(tree: &Tree) -> Vec<Vec<LocalId>> {
        let of_way = |start: &Option<usize>| {
            let mut all = Vec::new();
            let mut next = *start;
            while let Some(place) = next.map(|number| &tree.places[number]) {
                all.extend(place.locals.iter().copied());
                next = place.next;
            }
            all.sort();
            all
        };
        tree.starts.iter().map(of_way).collect()
    }

    /// The ways out of a function that turns this many values into results, one after the other.
    fn turning(count: u32) -> Vec<Vec<LocalId>> {
        let way = |at: u32| (at..count).chain(count..count + at).map(LocalId).collect();
        (0..count).map(way).collect()
    }

    // [ARC-14]
    #[test]
    fn each_way_out_lets_go_of_its_list() {
        let odd = [vec![3, 1], vec![], vec![1], vec![1, 2, 3], vec![3]];
        let odd = odd.map(|list| list.into_iter().map(LocalId).collect::<Vec<_>>());
        for lists in [odd.to_vec(), turning(1), turning(13), turning(64)] {
            let sorted = lists.iter().map(|list| {
                let mut list = list.clone();
                list.sort();
                list
            });
            assert_eq!(dropped(&made(&lists)), sorted.collect::<Vec<_>>());
        }
    }

    // [ARC-20]
    #[test]
    fn a_long_function_gets_a_tree_that_grows_little_more_than_the_function() {
        let tree = tree(&turning(1000)).unwrap();
        let size: usize = tree.places.iter().map(|place| place.locals.len()).sum();
        assert!(size < 20_000, "{size}");
    }

    // [ARC-14]
    #[test]
    fn short_functions_and_lists_that_only_grow_share_the_ends_of_their_lists() {
        assert!(tree(&turning(20)).is_none());
        let growing = |way: u32| (0..way).rev().map(LocalId).collect();
        assert!(tree(&(0..2000).map(growing).collect::<Vec<_>>()).is_none());
    }

    // [ARC-14]
    #[test]
    fn a_local_that_is_let_go_of_twice_stays_in_its_list() {
        let mut lists = turning(200);
        assert!(tree(&lists).is_some());
        lists[7].push(LocalId(7));
        assert!(tree(&lists).is_none());
    }
}
