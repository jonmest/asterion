//! Sets of whole numbers: all from the lowest to the highest, without a few (TYP-65).

use std::ops::RangeInclusive;

/// A set of whole numbers. It can have more numbers than are really possible, and never fewer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Numbers {
    low: i128,
    high: i128,
    /// Numbers between them that are not in it, sorted.
    without: Vec<i128>,
}

/// How many single numbers a set can leave out. More are not worth the time.
const MOST_LEFT_OUT: usize = 16;

impl Numbers {
    pub(crate) fn between(low: i128, high: i128) -> Self {
        Self::new(low, high, Vec::new())
    }

    pub(crate) fn one(number: i128) -> Self {
        Self::between(number, number)
    }

    /// The set without a number.
    pub(crate) fn none() -> Self {
        Self::between(1, 0)
    }

    pub(crate) fn all() -> Self {
        Self::between(i128::MIN, i128::MAX)
    }

    /// The set without numbers at its ends that it leaves out.
    fn new(mut low: i128, mut high: i128, mut without: Vec<i128>) -> Self {
        without.sort_unstable();
        without.dedup();
        while low <= high && without.contains(&low) {
            low = low.saturating_add(1);
        }
        while low <= high && without.contains(&high) {
            high = high.saturating_sub(1);
        }
        without.retain(|number| low < *number && *number < high);
        without.truncate(MOST_LEFT_OUT);
        if low > high {
            (low, high) = (1, 0);
        }
        Self { low, high, without }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.low > self.high
    }

    pub(crate) fn has(&self, number: i128) -> bool {
        self.low <= number && number <= self.high && !self.without.contains(&number)
    }

    /// Whether all of its numbers are in `range`.
    pub(crate) fn is_in(&self, range: &RangeInclusive<i128>) -> bool {
        self.is_empty() || (range.contains(&self.low) && range.contains(&self.high))
    }

    /// The highest number. `None` if there is none.
    pub(crate) fn highest(&self) -> Option<i128> {
        (!self.is_empty()).then_some(self.high)
    }

    /// Its number, if there is only one.
    pub(crate) fn single(&self) -> Option<i128> {
        (self.low == self.high).then_some(self.low)
    }

    pub(crate) fn without(&self, number: i128) -> Self {
        let mut without = self.without.clone();
        without.push(number);
        Self::new(self.low, self.high, without)
    }

    /// The numbers that are in both.
    pub(crate) fn and(&self, other: &Self) -> Self {
        let without = self.without.iter().chain(&other.without).copied();
        let (low, high) = (self.low.max(other.low), self.high.min(other.high));
        Self::new(low, high, without.collect())
    }

    /// The numbers that are in one of them, and those between.
    pub(crate) fn or(&self, other: &Self) -> Self {
        if self.is_empty() {
            return other.clone();
        }
        if other.is_empty() {
            return self.clone();
        }
        // Zero can lie between two sets, as between the negative and the positive numbers.
        let without = self
            .without
            .iter()
            .chain(&other.without)
            .copied()
            .chain([0]);
        let without = without.filter(|number| !self.has(*number) && !other.has(*number));
        let (low, high) = (self.low.min(other.low), self.high.max(other.high));
        Self::new(low, high, without.collect())
    }

    /// Each number with `more` added.
    pub(crate) fn moved(&self, more: i128) -> Self {
        if self.is_empty() {
            return Self::none();
        }
        let without = self
            .without
            .iter()
            .map(|number| number.saturating_add(more));
        let (low, high) = (
            self.low.saturating_add(more),
            self.high.saturating_add(more),
        );
        Self::new(low, high, without.collect())
    }

    pub(crate) fn negated(&self) -> Self {
        if self.is_empty() {
            return Self::none();
        }
        let negated = |number: i128| 0_i128.saturating_sub(number);
        let without = self.without.iter().copied().map(negated);
        Self::new(negated(self.high), negated(self.low), without.collect())
    }

    /// The sums of a number of each.
    pub(crate) fn plus(&self, other: &Self) -> Self {
        match (self.single(), other.single()) {
            (_, Some(more)) => self.moved(more),
            (Some(more), None) => other.moved(more),
            (None, None) if self.is_empty() || other.is_empty() => Self::none(),
            (None, None) => Self::between(
                self.low.saturating_add(other.low),
                self.high.saturating_add(other.high),
            ),
        }
    }

    /// The products of a number of each.
    pub(crate) fn times(&self, other: &Self) -> Self {
        let products = self.ends(other, i128::saturating_mul);
        // A product is 0 only if one of the numbers is.
        if self.has(0) || other.has(0) {
            products
        } else {
            products.without(0)
        }
    }

    /// The numbers divided by the others, rounded toward zero. A division by 0 gives nothing.
    pub(crate) fn divided(&self, other: &Self) -> Self {
        let Some(by) = other.single().filter(|by| *by != 0) else {
            let nearer = self.toward_zero();
            let furthest = nearer.high.max(0_i128.saturating_sub(nearer.low));
            return Self::between(0_i128.saturating_sub(furthest), furthest);
        };
        self.ends(&Self::one(by), i128::saturating_div)
    }

    /// Its numbers and all that are between them and 0, such as what is left after a division.
    pub(crate) fn toward_zero(&self) -> Self {
        Self::between(self.low.min(0), self.high.max(0))
    }

    /// The smaller numbers of each pair.
    pub(crate) fn least(&self, other: &Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::none();
        }
        let high = self.high.min(other.high);
        let part = |set: &Self| set.and(&Self::between(i128::MIN, high));
        part(self).or(&part(other))
    }

    /// The larger numbers of each pair.
    pub(crate) fn most(&self, other: &Self) -> Self {
        self.negated().least(&other.negated()).negated()
    }

    /// From the least to the most that `calculate` gives for the ends of both.
    fn ends(&self, other: &Self, calculate: fn(i128, i128) -> i128) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::none();
        }
        let results = [
            calculate(self.low, other.low),
            calculate(self.low, other.high),
            calculate(self.high, other.low),
            calculate(self.high, other.high),
        ];
        let [first, rest @ ..] = results;
        let low = rest.iter().fold(first, |least, one| least.min(*one));
        let high = rest.iter().fold(first, |most, one| most.max(*one));
        Self::between(low, high)
    }

    /// The numbers that give one of these when they are multiplied by `by`.
    pub(crate) fn before_times(&self, by: i128) -> Self {
        if by == 0 || self.is_empty() {
            return if self.has(0) {
                Self::all()
            } else {
                Self::none()
            };
        }
        let wide = self.ends(&Self::one(by), i128::saturating_div);
        if self.has(0) { wide } else { wide.without(0) }
    }

    /// The numbers that give one of these when they are divided by `by`.
    pub(crate) fn before_divided(&self, by: i128) -> Self {
        if by == 0 || self.is_empty() {
            return Self::none();
        }
        let products = self.ends(&Self::one(by), i128::saturating_mul);
        let more = by.saturating_abs().saturating_sub(1);
        let wide = Self::between(
            products.low.saturating_sub(more),
            products.high.saturating_add(more),
        );
        if self.has(0) { wide } else { wide.without(0) }
    }

    /// The numbers whose smaller one with `limit` is one of these.
    pub(crate) fn before_least(&self, limit: i128) -> Self {
        let below = self.and(&Self::between(i128::MIN, limit.saturating_sub(1)));
        if self.has(limit) {
            below.or(&Self::between(limit, i128::MAX))
        } else {
            below
        }
    }

    /// The numbers whose larger one with `limit` is one of these.
    pub(crate) fn before_most(&self, limit: i128) -> Self {
        let limit = 0_i128.saturating_sub(limit);
        self.negated().before_least(limit).negated()
    }
}

#[cfg(test)]
mod tests {
    use super::Numbers;

    fn set(low: i128, high: i128) -> Numbers {
        Numbers::between(low, high)
    }

    /// The numbers of a set from -30 to 30.
    fn listed(set: &Numbers) -> Vec<i128> {
        (-30..=30).filter(|number| set.has(*number)).collect()
    }

    /// Some sets with few numbers.
    fn some() -> Vec<Numbers> {
        let mut sets = vec![Numbers::none()];
        for low in -3..=3 {
            for high in low..=3 {
                sets.push(set(low, high));
                sets.push(set(low, high).without(0));
                sets.push(set(low, high).without(1).without(-1));
            }
        }
        sets
    }

    type Calculate = fn(i128, i128) -> Option<i128>;
    type Combine = fn(&Numbers, &Numbers) -> Numbers;
    type Before = fn(&Numbers, i128) -> Numbers;

    /// Whether `combined` has every result of a number of `one` and one of `other`.
    fn has_all(combined: &Numbers, calculate: Calculate, [one, other]: [&Numbers; 2]) -> bool {
        let pairs = listed(one)
            .into_iter()
            .flat_map(|a| listed(other).into_iter().map(move |b| (a, b)));
        let mut results = pairs.filter_map(|(a, b)| calculate(a, b));
        results.all(|result| combined.has(result))
    }

    // [TYP-65]
    #[test]
    fn a_set_has_every_result_of_its_numbers() {
        let operations: [(Calculate, Combine); 6] = [
            (|a, b| Some(a + b), Numbers::plus),
            (|a, b| Some(a * b), Numbers::times),
            (i128::checked_div, Numbers::divided),
            (i128::checked_rem, |a, _| a.toward_zero()),
            (|a, b| Some(a.min(b)), Numbers::least),
            (|a, b| Some(a.max(b)), Numbers::most),
        ];
        let sets = some();
        let pairs = sets
            .iter()
            .flat_map(|one| sets.iter().map(move |other| [one, other]));
        for [one, other] in pairs {
            for (calculate, combine) in operations {
                let combined = combine(one, other);
                assert!(
                    has_all(&combined, calculate, [one, other]),
                    "{one:?} {other:?} {combined:?}"
                );
            }
            let (both, either) = (one.and(other), one.or(other));
            for number in -4..=4 {
                let (in_one, in_other) = (one.has(number), other.has(number));
                assert_eq!(both.has(number), in_one && in_other);
                assert!(either.has(number) || !(in_one || in_other));
            }
        }
    }

    // [TYP-65]
    #[test]
    fn what_a_comparison_of_a_result_says_about_the_number_is_no_less() {
        let operations: [(Calculate, Before); 4] = [
            (|a, by| Some(a * by), Numbers::before_times),
            (|a, by| Some(a / by), Numbers::before_divided),
            (|a, limit| Some(a.min(limit)), Numbers::before_least),
            (|a, limit| Some(a.max(limit)), Numbers::before_most),
        ];
        let factors = [-3, -2, -1, 1, 2, 3];
        let sets = some();
        let pairs = sets.iter().flat_map(|set| factors.map(|by| (set, by)));
        for (results, by) in pairs {
            for (calculate, before) in operations {
                let before = before(results, by);
                let has_result = |a: &i128| calculate(*a, by).is_some_and(|one| results.has(one));
                let mut numbers = (-12..=12).filter(has_result);
                assert!(
                    numbers.all(|number| before.has(number)),
                    "{results:?} {by} {before:?}"
                );
            }
        }
    }

    // [TYP-65]
    #[test]
    fn zero_is_left_out_where_it_cannot_be() {
        let positive = set(1, 9);
        assert!(!positive.or(&set(-9, -1)).has(0));
        assert!(!positive.times(&set(-9, -1)).has(0));
        assert!(!set(-9, 9).without(1).moved(-1).has(0));
        assert!(!set(0, 9).without(0).without(1).moved(-1).has(0));
        assert!(!set(2, 9).divided(&Numbers::one(2)).has(0));
        assert!(set(1, 9).divided(&Numbers::one(2)).has(0));
        assert!(!set(1, 3).before_most(1).negated().is_empty());
        assert!(!set(1, 1).before_divided(3).has(0));
    }
}
