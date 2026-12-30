//! The whole numbers of a function, how they are calculated from each other, and what is known about
//! them at a place in the code (TYP-65).

use asterion_span::{UnorderedMap, UnorderedSet};

use crate::warnings::outside::possible::calculation::Operation;
use crate::warnings::outside::possible::facts::{Facts, Known, Limit};
use crate::warnings::outside::possible::numbers::Numbers;
use crate::warnings::outside::taint::{Doubt, OriginId, Origins};

/// One whole number of a function. It is the same wherever it is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct NumberId(usize);

/// Where a number comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Made {
    /// It is one of the program, about which nothing is known.
    Unknown,
    /// It is written in the code, or one of these whatever it is.
    Fixed(Numbers),
    /// It was read from one of these values from outside.
    Read(Vec<OriginId>),
    /// It is one of these two.
    Either(NumberId, NumberId),
    /// It is this one, at a place where more is known about it.
    There(NumberId, Numbers, Limit),
    Calculated(Operation, NumberId, NumberId),
}

/// A number, and the numbers of its type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Number {
    made: Made,
    of_type: Numbers,
    /// How many calculations follow each other up to it.
    depth: usize,
}

/// The numbers of one function. Two that are calculated in the same way are the same one.
#[derive(Default)]
pub(crate) struct Values {
    all: Vec<Number>,
    index: UnorderedMap<Number, NumberId>,
    /// The numbers with two sources that were compared with something that is not known.
    doubted: UnorderedSet<NumberId>,
}

/// What is known at a place in the code.
#[derive(Clone, Copy)]
pub(crate) struct Seen<'walk> {
    pub(crate) facts: &'walk Facts,
    pub(crate) origins: &'walk Origins,
    /// A comparison that leaves this much in doubt makes a number unknown.
    pub(crate) unknown_from: Doubt,
}

/// How many calculations are followed behind each other. A number after more of them is not known.
const DEEPEST: usize = 64;

/// How many numbers a comparison is followed back to.
const MOST_LEARNED: usize = 64;

/// A position that cannot be larger than this by its type, or by how it is calculated, may be one in a
/// table that was made for it, as in `letters[byte / 4]`.
const LARGEST_IN_TABLE: i128 = 65_535;

impl Values {
    fn add(&mut self, made: Made, of_type: Numbers) -> NumberId {
        let depth = self.depth(&made);
        if depth > DEEPEST {
            return self.unknown();
        }
        let number = Number {
            made,
            of_type,
            depth,
        };
        if let Some(known) = self.index.get(&number) {
            return *known;
        }
        let id = NumberId(self.all.len());
        self.all.push(number.clone());
        self.index.insert(number, id);
        id
    }

    fn depth(&self, made: &Made) -> usize {
        let of = |number: &NumberId| self.all.get(number.0).map_or(0, |number| number.depth);
        let before = match made {
            Made::Unknown | Made::Fixed(_) | Made::Read(_) => return 0,
            Made::Either(one, other) | Made::Calculated(_, one, other) => of(one).max(of(other)),
            Made::There(number, ..) => of(number),
        };
        before.saturating_add(1)
    }

    pub(crate) fn unknown(&mut self) -> NumberId {
        self.add(Made::Unknown, Numbers::all())
    }

    pub(crate) fn fixed(&mut self, numbers: Numbers) -> NumberId {
        self.add(Made::Fixed(numbers), Numbers::all())
    }

    /// The number that was read from these values. Whoever read it first may not have known its type,
    /// and a text can be read as two types.
    pub(crate) fn read(&mut self, origins: Vec<OriginId>, of_type: Numbers) -> NumberId {
        let id = self.add(Made::Read(origins), Numbers::none());
        if let Some(number) = self.all.get_mut(id.0) {
            number.of_type = if number.of_type == Numbers::all() {
                of_type
            } else {
                number.of_type.or(&of_type)
            };
        }
        id
    }

    /// One of these numbers. `None` if there are none.
    pub(crate) fn either(&mut self, numbers: &[NumberId]) -> Option<NumberId> {
        let (first, rest) = numbers.split_first()?;
        let mut all = *first;
        for number in rest {
            if *number != all {
                all = self.add(Made::Either(all, *number), Numbers::all());
            }
        }
        Some(all)
    }

    pub(crate) fn calculated(
        &mut self,
        operation: Operation,
        [left, right]: [NumberId; 2],
        of_type: Numbers,
    ) -> NumberId {
        self.add(Made::Calculated(operation, left, right), of_type)
    }

    /// The number as it is known at this place, for a place where less is known.
    pub(crate) fn there(&mut self, number: NumberId, seen: Seen<'_>) -> NumberId {
        if let Some(Made::Fixed(_) | Made::Unknown) = self.made(number) {
            return number;
        }
        match self.numbers(number, seen) {
            Some(numbers) => {
                let limit = self.limit_there(number, seen);
                let nothing = Seen {
                    facts: &Facts::default(),
                    ..seen
                };
                let is_new = self.numbers(number, nothing).as_ref() != Some(&numbers)
                    || self.limit_there(number, nothing) != limit;
                if is_new {
                    self.with(number, &Known { numbers, limit })
                } else {
                    number
                }
            }
            None => self.unknown(),
        }
    }

    /// The number, about which this is known.
    pub(crate) fn with(&mut self, number: NumberId, known: &Known) -> NumberId {
        let made = Made::There(number, known.numbers.clone(), known.limit);
        self.add(made, Numbers::all())
    }

    /// How large a number can be, for a place where less is known.
    pub(crate) fn limit_there(&self, number: NumberId, seen: Seen<'_>) -> Limit {
        let seen = Seen {
            unknown_from: Doubt::All,
            ..seen
        };
        if self.is_cut(number, seen) {
            Limit::Below
        } else {
            self.limit(number, seen)
        }
    }

    /// The numbers of the type of a number.
    pub(crate) fn of_type(&self, number: NumberId) -> Numbers {
        let number = self.all.get(number.0);
        number.map_or_else(Numbers::all, |number| number.of_type.clone())
    }

    /// The value from outside that a number was read from, if it is just that.
    pub(crate) fn origin(&self, number: NumberId) -> Option<OriginId> {
        match self.made(number) {
            Some(Made::Read(origins)) => match origins[..] {
                [origin] => Some(origin),
                _ => None,
            },
            _ => None,
        }
    }

    /// The number that is written in the code, or calculated from such ones.
    pub(crate) fn written(&self, number: NumberId, origins: &Origins) -> Option<i128> {
        let seen = Seen {
            facts: &Facts::default(),
            origins,
            unknown_from: Doubt::Numbers,
        };
        let numbers = self.numbers(number, seen);
        numbers.and_then(|numbers| numbers.single())
    }

    fn made(&self, number: NumberId) -> Option<&Made> {
        self.all.get(number.0).map(|number| &number.made)
    }

    /// The numbers that a number can be. `None` if it was compared with something that is not known,
    /// or calculated from it, so that nobody can say.
    pub(crate) fn numbers(&self, number: NumberId, seen: Seen<'_>) -> Option<Numbers> {
        self.possible(number, seen, &mut UnorderedMap::default())
    }

    fn possible(
        &self,
        id: NumberId,
        seen: Seen<'_>,
        found: &mut UnorderedMap<NumberId, Option<Numbers>>,
    ) -> Option<Numbers> {
        if let Some(known) = found.get(&id) {
            return known.clone();
        }
        let number = self.all.get(id.0)?;
        let numbers = match &number.made {
            Made::Unknown => None,
            _ if self.doubted.contains(&id) && seen.unknown_from == Doubt::Numbers => None,
            Made::Fixed(numbers) => Some(numbers.clone()),
            Made::Read(origins) => {
                let is_known = |id: &OriginId| seen.origins.doubt(*id) < seen.unknown_from;
                origins.iter().all(is_known).then(Numbers::all)
            }
            Made::Either(one, other) => {
                let one = self.possible(*one, seen, found);
                let other = self.possible(*other, seen, found);
                one.zip(other).map(|(one, other)| one.or(&other))
            }
            Made::There(number, numbers, _) => {
                let now = self.possible(*number, seen, found);
                now.map(|now| now.and(numbers))
            }
            Made::Calculated(operation, left, right) => {
                let left = self.possible(*left, seen, found);
                let right = self.possible(*right, seen, found);
                operation.results(left, right)
            }
        };
        let numbers = numbers.map(|numbers| {
            let numbers = numbers.and(&number.of_type);
            match seen.facts.get(id) {
                Some(known) => numbers.and(&known.numbers),
                None => numbers,
            }
        });
        found.insert(id, numbers.clone());
        numbers
    }

    /// Whether comparisons with numbers in the code leave out the largest numbers that it could be.
    fn is_cut(&self, number: NumberId, seen: Seen<'_>) -> bool {
        let highest = |facts: &Facts| {
            let numbers = self.numbers(number, Seen { facts, ..seen });
            numbers.and_then(|numbers| numbers.highest())
        };
        match (highest(seen.facts), highest(&Facts::default())) {
            (Some(now), Some(at_most)) => now < at_most,
            (None, _) => true,
            (Some(_), None) => false,
        }
    }

    /// Whether a position in an array with `len` elements, if that is known, was compared so that it
    /// is in it. `most` is what it can be at most: `Below` for a position, and `AtMostLength` for one
    /// behind the last element.
    pub(crate) fn is_limited(
        &self,
        number: NumberId,
        most: Limit,
        len: Option<usize>,
        seen: Seen<'_>,
    ) -> bool {
        // That it is not equal to something says nothing about how large it is.
        let seen = Seen {
            unknown_from: Doubt::All,
            ..seen
        };
        let limit = self.limit(number, seen);
        if limit == Limit::Below || limit == most {
            return true;
        }
        let numbers = self.numbers(number, seen);
        let Some(highest) = numbers.and_then(|numbers| numbers.highest()) else {
            return true;
        };
        match len.map(|len| i128::try_from(len).unwrap_or(i128::MAX)) {
            Some(len) => highest < len || (highest == len && most != Limit::Below),
            None => highest <= LARGEST_IN_TABLE || self.is_cut(number, seen),
        }
    }

    /// How the number is limited by something that is no number in the code.
    pub(crate) fn limit(&self, number: NumberId, seen: Seen<'_>) -> Limit {
        self.limited(number, seen, &mut UnorderedMap::default())
    }

    fn limited(
        &self,
        id: NumberId,
        seen: Seen<'_>,
        found: &mut UnorderedMap<NumberId, Limit>,
    ) -> Limit {
        if let Some(known) = found.get(&id) {
            return *known;
        }
        let own = match self.made(id) {
            None | Some(Made::Unknown | Made::Fixed(_)) => Limit::Below,
            Some(Made::Read(origins)) => {
                let is_asked = |id: &OriginId| seen.origins.doubt(*id) == Doubt::All;
                if origins.iter().any(is_asked) {
                    Limit::Below
                } else if origins.iter().all(|id| seen.origins.is_length(*id)) {
                    Limit::AtMostLength
                } else {
                    Limit::None
                }
            }
            Some(Made::Either(one, other)) => {
                let one = self.limited(*one, seen, found);
                one.or(self.limited(*other, seen, found))
            }
            Some(Made::There(number, _, limit)) => limit.and(self.limited(*number, seen, found)),
            Some(Made::Calculated(operation, left, right)) => {
                if *operation == Operation::Subtract && self.is_too_short(*left, *right, seen) {
                    Limit::None
                } else {
                    let left = self.limited(*left, seen, found);
                    operation.limit(left, self.limited(*right, seen, found))
                }
            }
        };
        let learned = seen.facts.get(id).map(|known| known.limit);
        let limit = own.and(learned.unwrap_or_default());
        found.insert(id, limit);
        limit
    }

    /// Whether `length` is a length that can be less than the number that is written as `less`. Then
    /// `items[items.len() - 1]` has no element to give.
    fn is_too_short(&self, length: NumberId, less: NumberId, seen: Seen<'_>) -> bool {
        let is_length = self
            .origin(length)
            .is_some_and(|origin| seen.origins.is_length(origin));
        let (Some(less), true) = (self.written_at(less), is_length) else {
            return false;
        };
        let shorter = Numbers::between(0, less.saturating_sub(1));
        let numbers = self.numbers(length, seen);
        numbers.is_some_and(|numbers| !numbers.and(&shorter).is_empty())
    }

    /// Notes that the number was compared with something that is not known, so that nobody can say
    /// what it is there.
    pub(crate) fn doubt(&mut self, number: NumberId, origins: &mut Origins) {
        let mut seen = UnorderedSet::default();
        let mut left = vec![number];
        while let Some(number) = left.pop() {
            if !seen.insert(number) {
                continue;
            }
            match self.made(number) {
                None | Some(Made::Unknown | Made::Fixed(_)) => {}
                Some(Made::Read(read)) => {
                    for origin in read {
                        origins.leave_in_doubt(*origin, Doubt::Numbers);
                    }
                }
                Some(Made::Either(..)) => {
                    self.doubted.insert(number);
                }
                Some(Made::There(number, ..)) => left.push(*number),
                Some(Made::Calculated(_, one, other)) => left.extend([*one, *other]),
            }
        }
    }

    /// Adds to `facts` that a number is one of `known`, and what that says about the numbers that it is
    /// calculated from.
    pub(crate) fn learn(&self, number: NumberId, known: &Known, facts: &mut Facts) {
        let mut next = vec![(number, known.clone())];
        for _ in 0..MOST_LEARNED {
            let Some((id, known)) = next.pop() else {
                return;
            };
            match self.made(id) {
                None | Some(Made::Unknown | Made::Fixed(_)) => continue,
                Some(Made::Read(_) | Made::Either(..)) => {}
                Some(Made::There(number, ..)) => next.push((*number, known.clone())),
                Some(Made::Calculated(operation, left, right)) => {
                    let parts = [*left, *right];
                    let numbers =
                        operation.before(parts.map(|part| self.written_at(part)), &known.numbers);
                    let limits = operation.limits_before(known.limit);
                    let before = numbers.into_iter().zip(limits);
                    for (part, (numbers, limit)) in parts.into_iter().zip(before) {
                        let numbers = numbers.unwrap_or_else(Numbers::all);
                        next.push((part, Known { numbers, limit }));
                    }
                }
            }
            facts.learn(id, &known);
        }
    }

    /// The number that is written in the code there.
    fn written_at(&self, number: NumberId) -> Option<i128> {
        let made = self.made(number)?;
        if let Made::Fixed(numbers) = made {
            numbers.single()
        } else {
            None
        }
    }

    /// Whether a comparison of the number says something about the numbers that it is calculated from.
    /// If not, those count as compared with something that is not known.
    pub(crate) fn is_followed_back(&self, number: NumberId) -> bool {
        match self.made(number) {
            Some(Made::Calculated(
                Operation::Add | Operation::Subtract | Operation::Least | Operation::Most,
                left,
                right,
            )) => {
                let is_fixed = |part: &NumberId| matches!(self.made(*part), Some(Made::Fixed(_)));
                [left, right].into_iter().any(is_fixed)
            }
            _ => true,
        }
    }
}
