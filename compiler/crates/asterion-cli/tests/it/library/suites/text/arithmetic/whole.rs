//! Whole numbers. `i128` has room for each number and for all results but some products.

use std::fmt::Display;

use crate::library::suites::cases::{Case, Right};

/// A type for whole numbers.
#[derive(Clone, Copy)]
struct Kind {
    name: &'static str,
    /// How many bits a number has.
    bits: u32,
    low: i128,
    high: i128,
}

/// The exponents of `pow` in `ours.ast`.
const EXPONENTS: [u32; 12] = [0, 1, 2, 3, 5, 7, 8, 15, 31, 63, 64, 1000];

fn signed(name: &'static str, bits: u32) -> Kind {
    Kind {
        name,
        bits,
        low: -(1 << (bits - 1)),
        high: (1 << (bits - 1)) - 1,
    }
}

fn unsigned(name: &'static str, bits: u32) -> Kind {
    Kind {
        name,
        bits,
        low: 0,
        high: (1 << bits) - 1,
    }
}

fn kinds() -> [Kind; 9] {
    [
        signed("i8", 8),
        signed("i16", 16),
        signed("i32", 32),
        signed("i64", 64),
        unsigned("u8", 8),
        unsigned("u16", 16),
        unsigned("u32", 32),
        unsigned("u64", 64),
        // TYP-45
        unsigned("usize", 53),
    ]
}

pub(super) fn cases() -> Vec<Case> {
    kinds().into_iter().flat_map(cases_of).collect()
}

fn cases_of(kind: Kind) -> Vec<Case> {
    let numbers = kind.edges();
    let mut cases = Vec::new();
    for a in &numbers {
        let a = *a;
        let mut add = |operation: &str, right: Vec<String>| {
            let texts: Vec<_> = [a].iter().chain(&numbers).map(i128::to_string).collect();
            let mut fields = vec![operation.as_bytes(), kind.name.as_bytes()];
            fields.extend(texts.iter().map(String::as_bytes));
            cases.push(Case::new(
                format!("{operation} {} {a}", kind.name),
                &fields,
                Right::Text(right.join(" ")),
            ));
        };
        for operation in PAIRS {
            let others = [a].into_iter().chain(numbers.iter().copied());
            let right = others.map(|b| kind.pair(operation, a, b));
            add(operation, right.collect());
        }
        let powers = EXPONENTS.map(|by| shown(a.checked_pow(by).filter(|it| kind.has(*it))));
        add("pow", powers.to_vec());
        let left = |by| (by < kind.bits).then(|| kind.wrapped(a.wrapping_shl(by)));
        add("left", (0..=64).map(|by| shown(left(by))).collect());
        let right = |by| (by < kind.bits).then(|| a >> by);
        add("right", (0..=64).map(|by| shown(right(by))).collect());
        add("alone", kind.alone(a));
        add("to", converted(a));
        add("base", (2..=36).map(|base| in_base(a, base)).collect());
    }
    cases
}

const PAIRS: [&str; 10] = [
    "add",
    "sub",
    "mul",
    "div",
    "rem",
    "operators",
    "saturating",
    "wrapping",
    "bits",
    "compare",
];

impl Kind {
    fn has(self, number: i128) -> bool {
        (self.low..=self.high).contains(&number)
    }

    /// The ends of all types and what is beside them, and some small numbers.
    fn edges(self) -> Vec<i128> {
        let ends = kinds().into_iter().flat_map(|kind| [kind.low, kind.high]);
        let around = ends.flat_map(|end| [end - 1, end, end + 1]);
        let roots = [46_340, 46_341, 3_037_000_499, 3_037_000_500];
        let mut all: Vec<_> = around
            .chain([2, 3, 7, 10, 11, 13, 100, 1_000, 65_521])
            .chain(roots)
            .flat_map(|number| [number, -number])
            .filter(|number| self.has(*number))
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    fn fits(self, number: Option<i128>) -> String {
        shown(number.filter(|number| self.has(*number)))
    }

    /// The number that the last bits are.
    fn wrapped(self, number: i128) -> i128 {
        let size = 1_i128 << self.bits;
        let rest = number.rem_euclid(size);
        if rest > self.high { rest - size } else { rest }
    }

    /// The number, or the end that it is beyond. No product is `None` but those of two `u64`.
    fn saturated(self, number: Option<i128>) -> i128 {
        number.unwrap_or(i128::MAX).clamp(self.low, self.high)
    }

    fn pair(self, operation: &str, a: i128, b: i128) -> String {
        let (sum, difference, product) = (Some(a + b), Some(a - b), a.checked_mul(b));
        let (quotient, rest) = (a.checked_div(b), a.checked_rem(b));
        match operation {
            "add" => self.fits(sum),
            "sub" => self.fits(difference),
            "mul" => self.fits(product),
            "div" => self.fits(quotient),
            "rem" => self.fits(rest),
            "operators" => {
                let around = rest.map(|rest| {
                    let is_other_way = rest != 0 && (rest < 0) != (b < 0);
                    if is_other_way { rest + b } else { rest }
                });
                [sum, difference, product, quotient, rest, around]
                    .map(|result| self.fits(result))
                    .join(",")
            }
            "saturating" => together([sum, difference, product].map(|it| self.saturated(it))),
            "wrapping" => together([a + b, a - b, a.wrapping_mul(b)].map(|it| self.wrapped(it))),
            "bits" => together([a & b, a | b, a ^ b]),
            "compare" => format!("{},{},{},{},{}", a < b, a <= b, a == b, a.max(b), a.min(b)),
            other => panic!("there is no {other}"),
        }
    }

    fn alone(self, a: i128) -> Vec<String> {
        let bits = a.rem_euclid(1 << self.bits);
        let trailing = bits.trailing_zeros().min(self.bits);
        let counts = [
            bits.count_ones(),
            bits.leading_zeros() + self.bits - 128,
            trailing,
        ];
        let numbers = [
            Some(self.wrapped(!a)),
            Some(a.abs()).filter(|it| self.has(*it)),
            Some(a.signum()),
        ];
        let numbers = numbers.map(shown).into_iter();
        numbers
            .chain(counts.map(|count| count.to_string()))
            .collect()
    }
}

/// A number in each other type, in the order of `ours.ast`.
fn converted(a: i128) -> Vec<String> {
    let mut found: Vec<_> = whole_types(Some(a));
    let text = a.to_string();
    found.push(text.parse::<f32>().unwrap().to_bits().to_string());
    found.push(text.parse::<f64>().unwrap().to_bits().to_string());
    found
}

/// A number in each type for whole numbers.
pub(super) fn whole_types(number: Option<i128>) -> Vec<String> {
    let kinds = kinds().into_iter();
    kinds.map(|kind| kind.fits(number)).collect()
}

fn shown<T: Display>(result: Option<T>) -> String {
    result.map_or_else(|| "-".to_owned(), |value| value.to_string())
}

fn together(numbers: [i128; 3]) -> String {
    numbers.map(|number| number.to_string()).join(",")
}

/// The digits of a number in a base.
fn in_base(number: i128, base: u32) -> String {
    let mut left = number.unsigned_abs();
    let mut digits = Vec::new();
    loop {
        let digit = u32::try_from(left % u128::from(base)).unwrap();
        digits.push(char::from_digit(digit, base).unwrap());
        left /= u128::from(base);
        if left == 0 {
            break;
        }
    }
    if number < 0 {
        digits.push('-');
    }
    digits.iter().rev().collect()
}
