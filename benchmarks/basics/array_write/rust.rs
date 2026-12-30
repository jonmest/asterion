fn mixed(numbers: &[i64], places: &[i64]) -> i64 {
    let mut mixed = numbers.to_vec();
    let mut counts = vec![0; 1000];
    for at in 0..mixed.len() {
        let other = places[at] as usize % (at + 1);
        let number = mixed[at];
        mixed.swap(at, other);
        counts[(number % 1000) as usize] += 1;
    }
    mixed[0] + mixed[mixed.len() / 2] * 7 + counts[42] * 11
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 1_000_000);
    let places: Vec<i64> = numbers.iter().rev().copied().collect();
    rounds::run(|| mixed(&numbers, &places).to_string());
}
