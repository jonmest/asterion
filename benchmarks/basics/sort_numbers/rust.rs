fn main() {
    let numbers = rounds::numbers(rounds::size(), 1_000_000);
    rounds::run(|| {
        let mut sorted = numbers.clone();
        sorted.sort();
        format!(
            "{}/{}/{}",
            sorted[0],
            sorted[sorted.len() / 2],
            sorted[sorted.len() - 1]
        )
    });
}
