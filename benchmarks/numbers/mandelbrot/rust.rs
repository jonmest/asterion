fn stays(x: f64, y: f64) -> bool {
    let (mut real, mut imaginary) = (0.0, 0.0);
    for _ in 0..50 {
        let next = real * real - imaginary * imaginary + x;
        imaginary = 2.0 * real * imaginary + y;
        real = next;
        if real * real + imaginary * imaginary > 4.0 {
            return false;
        }
    }
    true
}

fn inside(size: usize) -> usize {
    let place = |at| 2.0 * at as f64 / size as f64;
    let points =
        |row| (0..size).filter(move |column| stays(place(*column) - 1.5, place(row) - 1.0));
    (0..size).map(|row| points(row).count()).sum()
}

fn main() {
    let size = rounds::size();
    rounds::run(|| inside(size).to_string());
}
