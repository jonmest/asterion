fn primes(limit: usize) -> usize {
    let mut open = vec![true; limit];
    let mut found = 0;
    for number in 2..limit {
        if open[number] {
            found += 1;
            for multiple in (number * number..limit).step_by(number) {
                open[multiple] = false;
            }
        }
    }
    found
}

fn main() {
    let size = rounds::size();
    rounds::run(|| primes(size).to_string());
}
