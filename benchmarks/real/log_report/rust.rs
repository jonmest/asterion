use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

struct Entry<'log> {
    path: &'log str,
    status: u16,
    milliseconds: i64,
}

fn read_line(line: &str) -> Option<Entry<'_>> {
    let fields: Vec<&str> = line.split(' ').collect();
    let [_, _, path, status, time] = fields[..] else {
        return None;
    };
    Some(Entry {
        path: path.split_once('?').map_or(path, |(path, _)| path),
        status: status.parse().ok()?,
        milliseconds: time.strip_suffix("ms")?.parse().ok()?,
    })
}

/// The time that so many of a hundred requests did not take longer than. The times are sorted.
fn percentile(times: &[i64], percent: usize) -> i64 {
    let at = (times.len() * percent).max(1) / 100;
    times.get(at).copied().unwrap_or(0)
}

fn report(log: &str) -> Vec<String> {
    let entries: Vec<Entry> = log.lines().filter_map(read_line).collect();
    let mut paths: HashMap<&str, usize> = HashMap::new();
    let mut statuses: BTreeMap<u16, usize> = BTreeMap::new();
    for entry in &entries {
        *paths.entry(entry.path).or_default() += 1;
        *statuses.entry(entry.status).or_default() += 1;
    }
    let mut busiest: Vec<_> = paths.into_iter().collect();
    busiest.sort_by_key(|(path, count)| (Reverse(*count), *path));
    let mut times: Vec<i64> = entries.iter().map(|entry| entry.milliseconds).collect();
    times.sort();

    let busiest = busiest
        .iter()
        .take(3)
        .map(|(path, count)| format!("{path}={count}"));
    let statuses = statuses
        .iter()
        .map(|(status, count)| format!("{status}={count}"));
    let times = [50, 99].map(|percent| format!("p{percent}={}", percentile(&times, percent)));
    busiest.chain(statuses).chain(times).collect()
}

fn line(number: i64) -> String {
    if number % 50 == 0 {
        return "the server was started again".to_owned();
    }
    let method = if number % 3 == 0 { "POST" } else { "GET" };
    let path = number % 1000 * (number % 1000) / 5000;
    let query = if number % 4 == 0 {
        format!("?page={}", number % 9)
    } else {
        String::new()
    };
    let status = if number % 37 == 0 {
        500
    } else {
        200 + number % 2 * 104
    };
    format!(
        "2026-12-01T10:00:00Z {method} /books/{path}{query} {status} {}ms",
        number % 300
    )
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 1_000_000);
    let lines: Vec<String> = numbers.into_iter().map(line).collect();
    let log = lines.join("\n");
    rounds::run(|| report(&log).join(","));
}
