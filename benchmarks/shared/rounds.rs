//! What `rounds.ast` says, for Rust.

use std::hint::black_box;
use std::time::{Duration, Instant};

/// How large the work is. The compiler cannot see the number, so it cannot do the work before.
pub fn size() -> usize {
    black_box(argument(1))
}

/// Does the work until the time is over.
pub fn run(mut work: impl FnMut() -> String) {
    run_with(|| (), |()| work());
}

/// The same for work that uses up its input, which is made before each round and does not count.
pub fn run_with<T>(mut make: impl FnMut() -> T, mut work: impl FnMut(T) -> String) {
    let most = Duration::from_millis(argument(2) as u64);
    let least = if most.is_zero() { 1 } else { 3 };
    let start = Instant::now();
    let mut done = 0;
    while done < least || start.elapsed() < most {
        let input = make();
        let before = Instant::now();
        let result = black_box(work(input));
        let time = before.elapsed();
        println!("{} {result}", time.as_micros());
        done += 1;
    }
}

/// Numbers from 0 up to `below` that look like chance and are the same in every language.
pub fn numbers(count: usize, below: i64) -> Vec<i64> {
    let mut seed = 42;
    let next = || {
        seed = seed * 16807 % 2147483647;
        seed % below
    };
    std::iter::repeat_with(next).take(count).collect()
}

fn argument(position: usize) -> usize {
    let text = std::env::args().nth(position);
    text.expect("a size and a number of milliseconds")
        .parse()
        .expect("a whole number")
}
