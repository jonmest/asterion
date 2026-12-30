fn work(numbers: &[i64]) -> i64 {
    let tripled: Vec<i64> = numbers.iter().map(|number| number * 3).collect();
    let even: Vec<i64> = tripled
        .iter()
        .copied()
        .filter(|number| number % 2 == 0)
        .collect();
    let sum = even.iter().fold(0, |sum, number| sum + number);
    sum + tripled.len() as i64 + even.len() as i64
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 1000);
    rounds::run(|| work(&numbers).to_string());
}
