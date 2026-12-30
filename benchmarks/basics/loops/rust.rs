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

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| {
        let sum: i64 = (1..=size).map(steps).sum();
        sum.to_string()
    });
}
