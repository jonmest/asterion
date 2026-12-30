/// The last queen comes last. Nothing says that the try is given up.
fn check(row: i64, queens: &[i64]) -> Option<()> {
    for (away, queen) in (1..).zip(queens.iter().rev()) {
        if row == *queen || row == queen + away || row == queen - away {
            return None;
        }
    }
    Some(())
}

fn tried(size: i64, columns: i64, queens: &mut Vec<i64>, row: i64) -> Option<i64> {
    check(row, queens)?;
    queens.push(row);
    let ways = ways(size, columns - 1, queens);
    queens.pop();
    Some(ways)
}

fn ways(size: i64, columns: i64, queens: &mut Vec<i64>) -> i64 {
    if columns == 0 {
        return 1;
    }
    (0..size)
        .filter_map(|row| tried(size, columns, queens, row))
        .sum()
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| ways(size, size, &mut Vec::new()).to_string());
}
