fn fibonacci(number: i32) -> i64 {
    if number < 2 {
        i64::from(number)
    } else {
        fibonacci(number - 1) + fibonacci(number - 2)
    }
}

fn main() {
    let size = rounds::size() as i32;
    rounds::run(|| fibonacci(std::hint::black_box(size)).to_string());
}
