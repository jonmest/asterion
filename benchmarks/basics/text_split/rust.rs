fn amount(line: &str) -> Option<i64> {
    let mut fields = line.split(';').skip(1);
    let count: i64 = fields.next()?.parse().ok()?;
    let price: i64 = fields.next()?.trim().parse().ok()?;
    Some(count * price)
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 100_000);
    let line = |number: i64| {
        if number % 50 == 0 {
            "# a remark".to_owned()
        } else {
            format!("item {number};{}; {} ", number % 9, number % 1000)
        }
    };
    let text = numbers.into_iter().map(line).collect::<Vec<_>>().join("\n");
    rounds::run(|| text.lines().filter_map(amount).sum::<i64>().to_string());
}
