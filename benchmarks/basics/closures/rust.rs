type Step = Box<dyn Fn(i64) -> i64>;

fn plus(amount: i64) -> Step {
    Box::new(move |number| number + amount)
}

fn times(factor: i64) -> Step {
    Box::new(move |number| number * factor)
}

fn twice(change: impl Fn(i64) -> i64, number: i64) -> i64 {
    change(change(number))
}

fn changed(steps: &[Step], size: i64) -> i64 {
    let mut number = 1;
    for round in 0..size {
        for step in steps {
            number = step(number);
        }
        number = twice(|old| (old + round) % 1000003, number);
    }
    number
}

fn main() {
    let size = rounds::size() as i64;
    let steps = [plus(3), times(7), plus(-1), times(2)];
    rounds::run(|| changed(&steps, size).to_string());
}
