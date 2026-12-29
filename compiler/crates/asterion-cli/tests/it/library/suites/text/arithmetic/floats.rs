//! Numbers with fractions. What IEEE 754 fixes has to be the same to the last bit. The curves, `pow`,
//! `hypot`, and `atan2` are only as near as each library makes them, so one more or less in the last
//! places is right.

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::text::arithmetic::whole;

/// How many numbers of the type can be between two results of a curve.
const NEAR: u64 = 2;

const EDGES: [f64; 32] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.5,
    -0.5,
    0.499_999_999_999_999_94,
    1.5,
    2.5,
    -2.5,
    3.0,
    10.0,
    0.1,
    -0.1,
    1e-5,
    255.9,
    256.0,
    -128.9,
    65_535.5,
    2_147_483_647.5,
    -2_147_483_648.5,
    4_294_967_296.0,
    9_007_199_254_740_991.0,
    9_007_199_254_740_992.0,
    9_223_372_036_854_775_808.0,
    18_446_744_073_709_551_616.0,
    1e300,
    -1e300,
    1e-300,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
];

const PAIRS: [&str; 9] = [
    "add", "sub", "mul", "div", "rem", "pow", "hypot", "atan2", "compare",
];

/// The cases of a type. Both have the same functions, but no trait has them.
macro_rules! cases_of {
    ($kind:ident, $bits:ident, $edges:expr) => {{
        let numbers: Vec<$kind> = $edges;
        let mut cases = Vec::new();
        for (at, a) in numbers.iter().enumerate() {
            let a = *a;
            let others = || [a].into_iter().chain(numbers.iter().copied());
            let mut add = |operation: &str, right: Right| {
                let texts: Vec<_> = others().map(|it| it.to_bits().to_string()).collect();
                let mut fields = vec![operation.as_bytes(), stringify!($kind).as_bytes()];
                fields.extend(texts.iter().map(String::as_bytes));
                let name = format!("{operation} {} {a:?} {at}", stringify!($kind));
                cases.push(Case::new(name, &fields, right));
            };
            for operation in PAIRS {
                let result = |b: $kind| match operation {
                    "add" => a + b,
                    "sub" => a - b,
                    "mul" => a * b,
                    "div" => a / b,
                    "rem" => a % b,
                    "pow" => a.powf(b),
                    "hypot" => a.hypot(b),
                    "atan2" => a.atan2(b),
                    other => panic!("there is no {other}"),
                };
                let near = match operation {
                    "pow" | "hypot" | "atan2" => NEAR,
                    _ => 0,
                };
                let right = if operation == "compare" {
                    let texts = others().map(|b| {
                        // `NaN` equals itself and is above every other number (TYP-47).
                        let less = !a.is_nan() && (b.is_nan() || a < b);
                        let more = !b.is_nan() && (a.is_nan() || a > b);
                        let equal = !less && !more;
                        format!(
                            "{less},{},{equal},{},{more},{}",
                            less || equal,
                            !equal,
                            !less
                        )
                    });
                    Right::Text(texts.collect::<Vec<_>>().join(" "))
                } else {
                    let bits = others().map(|b| result(b));
                    is_near(bits.map(|it| bits_of!(it)).collect(), near, $bits::BITS)
                };
                add(operation, right);
            }
            let alone = [
                -a,
                a.abs(),
                a.floor(),
                a.ceil(),
                a.trunc(),
                a.round(),
                a.sqrt(),
            ];
            let alone = alone.map(|it| bits_of!(it)).to_vec();
            add("alone", is_near(alone, 0, $bits::BITS));
            let curves = [
                a.exp(),
                a.ln(),
                a.log2(),
                a.log10(),
                a.sin(),
                a.cos(),
                a.tan(),
                a.asin(),
                a.acos(),
                a.atan(),
            ];
            let curves = curves.map(|it| bits_of!(it)).to_vec();
            add("curves", is_near(curves, NEAR, $bits::BITS));
            add(
                "to",
                Right::Text(whole::whole_types(whole_of(a.into())).join(" ")),
            );
        }
        cases
    }};
}

/// The bits of a number, or `None` for `NaN`, which has many.
macro_rules! bits_of {
    ($number:expr) => {
        (!$number.is_nan()).then(|| u64::from($number.to_bits()))
    };
}

pub(super) fn cases() -> Vec<Case> {
    let small = |number: &f64| number.to_string().parse::<f32>().unwrap();
    let mut single: Vec<f32> = EDGES.iter().map(small).collect();
    single.extend([
        f32::MAX,
        f32::MIN_POSITIVE,
        f32::EPSILON,
        1e-45,
        16_777_217.0,
    ]);
    let mut double = EDGES.to_vec();
    double.extend([f64::MAX, f64::MIN_POSITIVE, f64::EPSILON, 5e-324]);

    let mut cases = cases_of!(f32, u32, single);
    cases.extend(cases_of!(f64, u64, double));
    cases
}

/// The whole number that a number without its fraction is. `None` if it is beyond all types.
fn whole_of(number: f64) -> Option<i128> {
    let is_small = number.abs() < 1e30;
    is_small.then(|| format!("{:.0}", number.trunc()).parse().unwrap())
}

/// Whether each result is at most `near` numbers away from the right one, and has its sign.
fn is_near(right: Vec<Option<u64>>, near: u64, bits: u32) -> Right {
    Right::Checked(Box::new(move |answer| {
        let given: Vec<_> = answer.split(' ').collect();
        if given.len() != right.len() {
            return Some(format!("has {} results", given.len()));
        }
        let mut both = given.iter().zip(&right).enumerate();
        both.find_map(|(at, (given, right))| {
            let is_right = match (given.parse::<u64>(), right) {
                (Err(_), None) => *given == "NaN",
                (Ok(given), Some(right)) => {
                    let has_sign = given >> (bits - 1) == right >> (bits - 1);
                    has_sign && given.abs_diff(*right) <= near
                }
                _ => false,
            };
            (!is_right).then(|| format!("the result {at} is {given}, not {right:?}"))
        })
    }))
}
