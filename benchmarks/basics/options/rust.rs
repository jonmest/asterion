fn half(number: i64) -> Option<i64> {
    (number % 2 == 0).then_some(number / 2)
}

fn quarter(number: i64) -> Option<i64> {
    half(number).and_then(half)
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| {
        let sum: i64 = (0..size).map(|number| quarter(number).unwrap_or(1)).sum();
        sum.to_string()
    });
}
