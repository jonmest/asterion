use std::collections::HashMap;

fn counted(words: &[String]) -> HashMap<&str, i64> {
    let mut counts = HashMap::new();
    for word in words {
        *counts.entry(word.as_str()).or_default() += 1;
    }
    counts
}

fn main() {
    let size = rounds::size();
    let numbers = rounds::numbers(size, size as i64 * 2);
    let words: Vec<String> = numbers
        .iter()
        .map(|number| format!("key {number}"))
        .collect();
    rounds::run(|| counted(&words).len().to_string());
}
