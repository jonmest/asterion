fn ways(all: i32, columns: i32, left: i32, right: i32) -> i32 {
    if columns == all {
        return 1;
    }
    let mut free = all & !(columns | left | right);
    let mut sum = 0;
    while free != 0 {
        let place = free & -free;
        free ^= place;
        sum += ways(
            all,
            columns | place,
            (left | place) << 1,
            (right | place) >> 1,
        );
    }
    sum
}

fn main() {
    let size = rounds::size();
    rounds::run(|| ways((1 << size) - 1, 0, 0, 0).to_string());
}
