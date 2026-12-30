/// What comes after a step waits until all later steps are done: a call that is not the last thing.
fn result(count: i64, last: i64) -> i64 {
    if count == 0 {
        return last;
    }
    let later = result(count - 1, last);
    ((count - 1) * 503 + later * 37) % 1009
}

fn main() {
    let size = rounds::size();
    rounds::run(|| (0..size).fold(42, |last, _| result(1000, last)).to_string());
}
