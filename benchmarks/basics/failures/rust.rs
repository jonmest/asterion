enum Problem {
    SoldOut { item: i64 },
    TooMany,
}

fn in_stock(item: i64) -> Result<i64, Problem> {
    if item % 100 == 99 {
        return Err(Problem::SoldOut { item });
    }
    Ok(item % 7)
}

fn price(item: i64) -> Result<i64, Problem> {
    let count = in_stock(item)?;
    if count > 6 {
        return Err(Problem::TooMany);
    }
    Ok(count * 3 + 1)
}

fn sum(size: i64) -> (i64, i64) {
    let (mut sum, mut missing) = (0, 0);
    for item in 0..size {
        match price(item) {
            Ok(price) => sum += price,
            Err(Problem::SoldOut { item }) => missing += item % 10,
            Err(Problem::TooMany) => missing += 1,
        }
    }
    (sum, missing)
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| {
        let (sum, missing) = sum(size);
        format!("{sum}/{missing}")
    });
}
