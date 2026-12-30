use serde::Deserialize;

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "product")]
    _product: String,
    count: i64,
    price: f64,
}

#[derive(Deserialize)]
struct Order {
    #[serde(rename = "id")]
    _id: i64,
    #[serde(rename = "customer")]
    _customer: String,
    note: Option<String>,
    is_paid: bool,
    lines: Vec<Line>,
}

fn text(number: i64) -> String {
    let note = if number % 4 == 0 {
        format!(r#""say \"please\" to customer {number}""#)
    } else {
        "null".to_owned()
    };
    let line = |at| {
        format!(
            r#"{{"product":"product {at}","count":{},"price":{}.25}}"#,
            at + 1,
            number % 100
        )
    };
    let lines: Vec<String> = (0..number % 3 + 1).map(line).collect();
    format!(
        r#"{{"id":{number},"customer":"customer {number}","note":{note},"is_paid":{},"lines":[{}]}}"#,
        number % 2 == 0,
        lines.join(",")
    )
}

fn total(orders: &[Order]) -> f64 {
    let paid = orders
        .iter()
        .filter(|order| order.is_paid && order.note.is_some());
    let lines = paid.flat_map(|order| &order.lines);
    lines.map(|line| line.price * line.count as f64).sum()
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 100_000);
    let texts: Vec<String> = numbers.into_iter().map(text).collect();
    let text = format!("[{}]", texts.join(","));
    rounds::run(|| {
        let orders: Vec<Order> = serde_json::from_str(&text).expect("the orders are right");
        format!("{:.2}", total(&orders))
    });
}
