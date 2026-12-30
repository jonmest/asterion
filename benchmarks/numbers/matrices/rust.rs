type Matrix = Vec<Vec<f64>>;

fn matrix(size: usize, change: impl Fn(f64, f64) -> f64) -> Matrix {
    let row = |row| {
        (0..size)
            .map(|column| change(row as f64, column as f64))
            .collect()
    };
    (0..size).map(row).collect()
}

fn times(one: &Matrix, other: &Matrix) -> Matrix {
    let column = |at| other.iter().map(|row| row[at]).collect();
    let columns: Matrix = (0..other.len()).map(column).collect();
    let cell = |row: &[f64], column: &[f64]| row.iter().zip(column).map(|(a, b)| a * b).sum();
    one.iter()
        .map(|row| columns.iter().map(|column| cell(row, column)).collect())
        .collect()
}

fn main() {
    let size = rounds::size();
    let one = matrix(size, |row, column| (row - column) / 10.0);
    let other = matrix(size, |row, column| (row + column) / 100.0);
    rounds::run(|| {
        let product = times(&one, &other);
        format!("{:.3}/{:.3}", product[size / 2][size / 2], product[0][1])
    });
}
