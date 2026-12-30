//! The text about what every task does (PRG-55). Tasks that do the same at the same place are
//! written once, because a service has thousands of them.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::time::Duration;

use asterion_runtime_panics::trace;
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::{Does, Seen};
use asterion_runtime_values::text;

/// How many tasks of a group are named.
const NAMED: usize = 3;

/// `Inspect.tasks()`.
#[must_use]
pub fn tasks() -> u64 {
    text::new(&written_now())
}

/// What every task does now, as lines that each end with a line end.
#[must_use]
pub fn written_now() -> String {
    written(&tasks::all_tasks(), trace::listed)
}

/// What a test does that does not end (MOD-22), as lines that each come after a line end: only its
/// calls, if it has no other tasks.
#[must_use]
pub fn written_in_test() -> String {
    let tasks = tasks::all_in_test();
    if let [Seen { does, calls, .. }] = tasks.as_slice()
        && *does == Does::Runs
    {
        return trace::listed(calls);
    }
    let mut text = String::new();
    for mut group in groups(&tasks) {
        // The time of the simulation says nothing about the machine.
        group.times = None;
        let line = first_line(&group, "the body of `async.simulated`");
        let calls = trace::listed(group.calls).replace('\n', "\n  ");
        // Writing to a `String` cannot fail.
        write!(text, "\n  {line}{calls}").ok();
    }
    text
}

/// The tasks that do the same, in the order of the first of them.
struct Group<'seen> {
    does: &'seen Does,
    numbers: Vec<u64>,
    /// The shortest and the longest time that one of them waits.
    times: Option<(Duration, Duration)>,
    calls: &'seen [u64],
}

/// The text about `tasks`, which are in the order of their numbers. `listed` gives the lines of a
/// list of calls, each after a line end.
fn written(tasks: &[Seen], listed: impl Fn(&[u64]) -> String) -> String {
    let ending = if tasks.len() == 1 { "" } else { "s" };
    let mut text = format!("{} task{ending}\n", tasks.len());
    for group in &groups(tasks) {
        let calls = listed(group.calls);
        // Writing to a `String` cannot fail.
        writeln!(text, "\n{}{calls}", first_line(group, "`main`")).ok();
    }
    text
}

fn groups(tasks: &[Seen]) -> Vec<Group<'_>> {
    let mut groups: Vec<Group<'_>> = Vec::new();
    let mut known = BTreeMap::new();
    for task in tasks {
        let (what, time) = match &task.does {
            Does::Runs => ("runs", None),
            Does::Ready => ("is ready", None),
            Does::Waits(what, time) => (what.as_str(), Some(*time)),
        };
        let position = *known.entry((what, &task.calls)).or_insert(groups.len());
        if let Some(group) = groups.get_mut(position) {
            group.numbers.push(task.number);
            if let (Some((shortest, longest)), Some(time)) = (&mut group.times, time) {
                *shortest = time.min(*shortest);
                *longest = time.max(*longest);
            }
        } else {
            groups.push(Group {
                does: &task.does,
                numbers: vec![task.number],
                times: time.map(|time| (time, time)),
                calls: &task.calls,
            });
        }
    }
    groups
}

/// Such as "tasks 4, 7, 12, and 1190 more wait for the database, for 120 ms to 3.4 s".
/// `first` is the name of the task without a number.
fn first_line(group: &Group<'_>, first: &str) -> String {
    let named: Vec<String> = group
        .numbers
        .iter()
        .take(NAMED)
        .map(u64::to_string)
        .collect();
    let more = group.numbers.len() - named.len();
    let is_one = group.numbers.len() == 1;
    let who = match (group.numbers.as_slice(), named.as_slice()) {
        ([0], _) => first.to_owned(),
        ([number], _) => format!("task {number}"),
        (_, [first, second]) if more == 0 => format!("tasks {first} and {second}"),
        (_, [first, second, third]) if more == 0 => {
            format!("tasks {first}, {second}, and {third}")
        }
        _ => format!("tasks {}, and {more} more", named.join(", ")),
    };
    let does = match (group.does, is_one) {
        (Does::Runs, true) => "runs".to_owned(),
        (Does::Runs, false) => "run".to_owned(),
        (Does::Ready, true) => "is ready and waits for a thread".to_owned(),
        (Does::Ready, false) => "are ready and wait for a thread".to_owned(),
        (Does::Waits(what, _), true) => format!("waits {what}"),
        (Does::Waits(what, _), false) => format!("wait {what}"),
    };
    let times = group
        .times
        .map(|(shortest, longest)| (time(shortest), time(longest)));
    match times {
        None => format!("{who} {does}"),
        Some((shortest, longest)) if shortest == longest => format!("{who} {does}, for {longest}"),
        Some((shortest, longest)) => format!("{who} {does}, for {shortest} to {longest}"),
    }
}

/// A time as a person reads it: `120 ms`, `3.4 s`, `12 min`, or `5 h`.
fn time(time: Duration) -> String {
    let (seconds, millis) = (time.as_secs(), time.subsec_millis());
    match seconds {
        0 => format!("{millis} ms"),
        1..60 => format!("{seconds}.{} s", millis / 100),
        60..3600 => format!("{} min", seconds / 60),
        _ => format!("{} h", seconds / 3600),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use asterion_runtime_tasks::{Does, Seen};

    use super::{time, written};

    fn waits(number: u64, what: &str, millis: u64, calls: &[u64]) -> Seen {
        Seen {
            number,
            does: Does::Waits(what.to_owned(), Duration::from_millis(millis)),
            calls: calls.to_vec(),
        }
    }

    // [PRG-55]
    #[test]
    fn tasks_that_do_the_same_at_the_same_place_are_written_once() {
        let runs = |number| Seen {
            number,
            does: Does::Runs,
            calls: vec![5],
        };
        let mut tasks = vec![
            waits(0, "for a request", 61_000, &[1]),
            waits(1, "for the database", 1_250, &[2, 1]),
            waits(2, "for the database", 90, &[3, 1]),
            waits(3, "for the database", 90, &[2, 1]),
            runs(4),
            runs(5),
        ];
        tasks.extend((6..20).map(|number| waits(number, "for the database", number, &[2, 1])));
        let listed = |calls: &[u64]| {
            let lines: Vec<_> = calls
                .iter()
                .map(|call| format!("\n  call {call}"))
                .collect();
            lines.concat()
        };
        let expected = "20 tasks\n\n\
            `main` waits for a request, for 1 min\n  call 1\n\n\
            tasks 1, 3, 6, and 13 more wait for the database, for 6 ms to 1.2 s\n  call 2\n  call 1\n\n\
            task 2 waits for the database, for 90 ms\n  call 3\n  call 1\n\n\
            tasks 4 and 5 run\n  call 5\n";
        assert_eq!(written(&tasks, listed), expected);
        assert_eq!(written(&[], listed), "0 tasks\n");
    }

    // [PRG-55]
    #[test]
    fn a_time_has_the_unit_that_fits() {
        let shown = [0, 999, 1_000, 59_999, 60_000, 3_599_000, 7_200_000];
        let shown = shown.map(|millis| time(Duration::from_millis(millis)));
        let expected = [
            "0 ms", "999 ms", "1.0 s", "59.9 s", "1 min", "59 min", "2 h",
        ];
        assert_eq!(shown, expected);
    }
}
