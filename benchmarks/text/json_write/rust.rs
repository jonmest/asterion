use serde::Serialize;

#[derive(Serialize)]
struct Line {
    product: String,
    count: i64,
    price: f64,
}

#[derive(Serialize)]
struct Order {
    id: i64,
    customer: String,
    note: Option<String>,
    is_paid: bool,
    lines: Vec<Line>,
}

fn order(number: i64) -> Order {
    let line = |at| Line {
        product: format!("product {at}"),
        count: at + 1,
        price: (number % 100) as f64 + 0.25,
    };
    Order {
        id: number,
        customer: format!("customer {number}"),
        note: (number % 4 == 0).then(|| format!("say \"please\" to customer {number}")),
        is_paid: number % 2 == 0,
        lines: (0..number % 3 + 1).map(line).collect(),
    }
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 100_000);
    let orders: Vec<Order> = numbers.into_iter().map(order).collect();
    rounds::run(|| {
        let text = serde_json::to_string(&orders).expect("orders can be written");
        text.len().to_string()
    });
}
