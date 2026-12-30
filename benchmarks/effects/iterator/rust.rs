fn emit_all(count: i64, emit: &mut dyn FnMut(i64)) {
    for number in 0..count {
        emit(number);
    }
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| {
        let mut sum = 0;
        emit_all(size, &mut |number| sum = (sum * 31 + number) % 1000003);
        sum.to_string()
    });
}
