fn collected(size: i64) -> Vec<i64> {
    let mut found = Vec::new();
    for number in 0..size {
        if number % 3 != 0 {
            found.push(number * number % 1000);
        }
    }
    found
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| {
        let found = collected(size);
        format!("{}/{}", found.len(), found[found.len() / 2])
    });
}
