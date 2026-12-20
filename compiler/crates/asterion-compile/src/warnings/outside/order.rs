//! The order in which the functions of a program are followed: each after the functions that it
//! calls, and functions that call each other in a group (TYP-65).

/// A group of functions that call each other, by their positions.
pub(crate) struct Group {
    pub(crate) members: Vec<usize>,
    /// Whether a member calls itself, through others or directly.
    pub(crate) circle: Circle,
}

/// Whether the functions of a group call themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Circle {
    Yes,
    No,
}

/// What the search knows about one function.
#[derive(Clone, Copy)]
struct Seen {
    /// How many functions the search found before this one.
    order: usize,
    low: usize,
    waiting: bool,
}

/// The groups of the functions whose calls are `calls`, each after the groups that it calls.
pub(crate) fn groups(calls: &[Vec<usize>]) -> Vec<Group> {
    let mut search = Search {
        calls,
        seen: vec![None; calls.len()],
        stack: Vec::new(),
        groups: Vec::new(),
    };
    for start in 0..calls.len() {
        if search.seen.get(start).copied().flatten().is_none() {
            search.from(start);
        }
    }
    search.groups
}

/// Tarjan's search for strongly connected components, without recursion.
struct Search<'calls> {
    calls: &'calls [Vec<usize>],
    seen: Vec<Option<Seen>>,
    stack: Vec<usize>,
    groups: Vec<Group>,
}

impl Search<'_> {
    fn from(&mut self, start: usize) {
        let mut next = 0;
        self.enter(start, &mut next);
        // Each entry is a function, and how many of its calls were followed.
        let mut path = vec![(start, 0_usize)];
        while let Some((function, followed)) = path.pop() {
            let callees = self.calls.get(function).map_or(&[][..], Vec::as_slice);
            if let Some(callee) = callees.get(followed).copied() {
                path.push((function, followed.saturating_add(1)));
                match self.seen.get(callee).copied().flatten() {
                    None => {
                        self.enter(callee, &mut next);
                        path.push((callee, 0));
                    }
                    Some(seen) if seen.waiting => self.lower(function, seen.order),
                    Some(_) => {}
                }
                continue;
            }
            if let Some(&(caller, _)) = path.last() {
                let low = self.low(function);
                self.lower(caller, low);
            }
            if self.low(function) == self.order(function) {
                self.close(function);
            }
        }
    }

    fn enter(&mut self, function: usize, next: &mut usize) {
        let seen = Seen {
            order: *next,
            low: *next,
            waiting: true,
        };
        if let Some(slot) = self.seen.get_mut(function) {
            *slot = Some(seen);
        }
        *next = next.saturating_add(1);
        self.stack.push(function);
    }

    fn lower(&mut self, function: usize, low: usize) {
        if let Some(Some(seen)) = self.seen.get_mut(function) {
            seen.low = seen.low.min(low);
        }
    }

    fn low(&self, function: usize) -> usize {
        self.seen
            .get(function)
            .copied()
            .flatten()
            .map_or(0, |seen| seen.low)
    }

    fn order(&self, function: usize) -> usize {
        self.seen
            .get(function)
            .copied()
            .flatten()
            .map_or(0, |seen| seen.order)
    }

    /// Takes the group of `function` from the stack.
    fn close(&mut self, function: usize) {
        let mut members = Vec::new();
        while let Some(member) = self.stack.pop() {
            if let Some(Some(seen)) = self.seen.get_mut(member) {
                seen.waiting = false;
            }
            members.push(member);
            if member == function {
                break;
            }
        }
        members.reverse();
        let calls_itself = self
            .calls
            .get(function)
            .is_some_and(|callees| callees.contains(&function));
        let circle = if members.len() > 1 || calls_itself {
            Circle::Yes
        } else {
            Circle::No
        };
        self.groups.push(Group { members, circle });
    }
}

#[cfg(test)]
mod tests {
    use super::{Circle, groups};

    #[test]
    fn callees_come_first_and_circles_are_groups() {
        // 0 calls 1, 1 calls 2 and 3, 2 calls 1, and 3 calls itself.
        let calls = vec![vec![1], vec![2, 3], vec![1], vec![3], vec![]];
        let found = groups(&calls);
        let members: Vec<_> = found.iter().map(|group| group.members.clone()).collect();
        assert_eq!(members, vec![vec![3], vec![1, 2], vec![0], vec![4]]);
        let circles: Vec<_> = found.iter().map(|group| group.circle).collect();
        assert_eq!(
            circles,
            vec![Circle::Yes, Circle::Yes, Circle::No, Circle::No]
        );
    }
}
