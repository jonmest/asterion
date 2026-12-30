use std::collections::HashMap;

fn sum(prices: &HashMap<i64, i64>) -> i64 {
    let wanted = prices.iter().filter(|(item, _)| *item % 3 == 0);
    wanted.map(|(_, price)| price).sum()
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 1_000_000_000);
    let prices = numbers
        .into_iter()
        .map(|number| (number, number % 100))
        .collect();
    rounds::run(|| sum(&prices).to_string());
}
