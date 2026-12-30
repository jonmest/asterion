struct Triple {
    a: i64,
    b: i64,
    c: i64,
}

fn check(triple: Triple, sum: i64) -> Option<Triple> {
    (triple.a + triple.b + triple.c == sum).then_some(triple)
}

fn search(size: i64, sum: i64, found: &mut dyn FnMut(Triple)) {
    for a in 1..=size {
        for b in 1..a {
            for c in 1..b {
                if let Some(triple) = check(Triple { a, b, c }, sum) {
                    found(triple);
                }
            }
        }
    }
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| {
        let mut total = 0;
        search(size, size, &mut |Triple { a, b, c }| {
            total = (total + 53 * a + 2809 * b + 148877 * c) % 1000000007;
        });
        total.to_string()
    });
}
