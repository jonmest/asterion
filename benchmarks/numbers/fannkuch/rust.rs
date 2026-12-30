fn turns(order: &[usize]) -> i64 {
    let mut order = order.to_vec();
    let mut turns = 0;
    while order[0] != 0 {
        let last = order[0];
        order[..=last].reverse();
        turns += 1;
    }
    turns
}

/// Makes the next order, or says that there is none.
fn next(order: &mut [usize], left: &mut [usize]) -> bool {
    for place in 1..order.len() {
        order[..=place].rotate_left(1);
        if left[place] > 0 {
            left[place] -= 1;
            return true;
        }
        left[place] = place;
    }
    false
}

fn most_turns(size: usize) -> (i64, i64) {
    let mut order: Vec<usize> = (0..size).collect();
    let mut left = order.clone();
    let (mut sum, mut most, mut sign) = (0, 0, 1);
    loop {
        let count = turns(&order);
        most = most.max(count);
        sum += sign * count;
        sign = -sign;
        if !next(&mut order, &mut left) {
            return (sum, most);
        }
    }
}

fn main() {
    let size = rounds::size();
    rounds::run(|| {
        let (sum, most) = most_turns(size);
        format!("{sum}/{most}")
    });
}
