use std::collections::HashMap;

fn sum(prices: &HashMap<String, i64>, words: &[String]) -> i64 {
    words
        .iter()
        .map(|word| prices.get(word).unwrap_or(&1))
        .sum()
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 1_000_000);
    let key = |number: &i64| format!("key {number}");
    let words: Vec<String> = numbers.iter().map(key).collect();
    let known = numbers.iter().filter(|number| *number % 2 == 0);
    let prices = known.map(|number| (key(number), *number)).collect();
    rounds::run(|| sum(&prices, &words).to_string());
}
