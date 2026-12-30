use std::cmp::Reverse;
use std::collections::HashMap;

fn most_common(text: &str, count: usize) -> Vec<(String, usize)> {
    let text = text.to_lowercase();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for word in text.split_whitespace() {
        *counts.entry(word).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(word, times)| (Reverse(*times), *word));
    let first = counts.into_iter().take(count);
    first
        .map(|(word, times)| (word.to_owned(), times))
        .collect()
}

fn main() {
    let word = |number: i64| {
        let word = format!("word{}", number * number / 3000);
        if number % 7 == 0 {
            word.to_uppercase()
        } else {
            word
        }
    };
    let words: Vec<String> = rounds::numbers(rounds::size(), 3000)
        .into_iter()
        .map(word)
        .collect();
    let text = words.join(" ");
    rounds::run(|| {
        let common = most_common(&text, 3);
        let shown: Vec<String> = common
            .iter()
            .map(|(word, times)| format!("{word}:{times}"))
            .collect();
        shown.join(",")
    });
}
