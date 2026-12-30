use serde::Deserialize;

#[derive(Deserialize)]
struct Sale {
    #[serde(rename = "id")]
    _id: i64,
    item: String,
    count: i64,
    price: f64,
}

fn row(number: i64) -> String {
    let item = if number % 5 == 0 {
        format!(r#""cake, {} ""big"" ones""#, number % 10)
    } else {
        format!("tea {number}")
    };
    format!("{number},{item},{},{}.5", number % 9, number % 100)
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 100_000);
    let rows: Vec<String> = numbers.into_iter().map(row).collect();
    let text = format!("id,item,count,price\n{}\n", rows.join("\n"));
    rounds::run(|| {
        let mut reader = csv::Reader::from_reader(text.as_bytes());
        let sales: Result<Vec<Sale>, _> = reader.deserialize().collect();
        let sales = sales.expect("the table is right");
        let length: usize = sales.iter().map(|sale| sale.item.len()).sum();
        let total: f64 = sales
            .iter()
            .map(|sale| sale.count as f64 * sale.price)
            .sum();
        format!("{length}/{total:.1}")
    });
}
