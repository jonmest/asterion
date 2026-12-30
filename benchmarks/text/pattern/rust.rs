use std::sync::LazyLock;

use regex::Regex;

static REQUEST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(GET|POST) (/[a-z]+)/\d+ (\d{3}) (\d+)ms").expect("a pattern"));

fn slow_time(log: &str) -> (i64, i64) {
    let (mut count, mut time) = (0, 0);
    for found in REQUEST.captures_iter(log) {
        if &found[3] == "500" {
            count += 1;
        }
        time += found[4].parse().unwrap_or(0);
    }
    (count, time)
}

fn line(number: i64) -> String {
    let method = if number % 3 == 0 { "POST" } else { "GET" };
    let status = if number % 11 == 0 { 500 } else { 200 };
    format!(
        "2026-12-01T10:00:00Z info {method} /books/{number} {status} {}ms from 10.0.0.{}",
        number % 300,
        number % 250
    )
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 100_000);
    let lines: Vec<String> = numbers.into_iter().map(line).collect();
    let log = lines.join("\n");
    rounds::run(|| {
        let (count, time) = slow_time(&log);
        format!("{count}/{time}")
    });
}
