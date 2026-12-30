use rayon::prelude::*;

fn steps(start: i64) -> i64 {
    let mut number = start;
    let mut steps = 0;
    while number != 1 {
        number = if number % 2 == 0 {
            number / 2
        } else {
            3 * number + 1
        };
        steps += 1;
    }
    steps
}

fn part(from: i64, size: i64) -> i64 {
    (from..from + size).map(steps).sum()
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| {
        let starts = (0..64).into_par_iter().map(|number| number * size + 1);
        let sum: i64 = starts.map(|from| part(from, size)).sum();
        sum.to_string()
    });
}
