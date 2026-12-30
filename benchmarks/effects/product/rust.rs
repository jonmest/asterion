/// `Err` holds the result of a product that ended early, which is `otherwise`.
fn product(numbers: &[i64], otherwise: i64) -> Result<i64, i64> {
    match numbers {
        [] => Ok(1),
        [0, ..] => Err(otherwise),
        [first, rest @ ..] => Ok(first * product(rest, otherwise)? % 1000003),
    }
}

fn whole(numbers: &[i64], otherwise: i64) -> i64 {
    product(numbers, otherwise).unwrap_or_else(|result| result)
}

fn main() {
    let size = rounds::size() as i64;
    let numbers: Vec<i64> = (0..=1000).rev().collect();
    rounds::run(|| {
        let next = |last, round| (whole(&numbers, last) * 31 + round) % 1009;
        (0..size).fold(0, next).to_string()
    });
}
