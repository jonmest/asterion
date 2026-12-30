fn cell(row: usize, column: usize) -> f64 {
    1.0 / ((row + column) * (row + column + 1) / 2 + row + 1) as f64
}

fn times(vector: &[f64], cell: impl Fn(usize, usize) -> f64) -> Vec<f64> {
    let row = |row| {
        let cells = vector.iter().enumerate();
        cells
            .map(|(column, number)| cell(row, column) * number)
            .sum()
    };
    (0..vector.len()).map(row).collect()
}

fn times_both(vector: &[f64]) -> Vec<f64> {
    times(&times(vector, cell), |row, column| cell(column, row))
}

fn product(one: &[f64], other: &[f64]) -> f64 {
    one.iter().zip(other).map(|(a, b)| a * b).sum()
}

fn norm(size: usize) -> f64 {
    let mut first = vec![1.0; size];
    let mut second = Vec::new();
    for _ in 0..10 {
        second = times_both(&first);
        first = times_both(&second);
    }
    (product(&first, &second) / product(&second, &second)).sqrt()
}

fn main() {
    let size = rounds::size();
    rounds::run(|| format!("{:.9}", norm(size)));
}
