struct Order {
    id: i64,
    customer: String,
    total: i64,
}

fn line(order: &Order) -> String {
    let Order {
        id,
        customer,
        total,
    } = order;
    format!(
        "order {id} of {customer}: {}.{:02} EUR",
        total / 100,
        total % 100
    )
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 100_000);
    let orders: Vec<Order> = numbers
        .into_iter()
        .map(|number| Order {
            id: number,
            customer: format!("customer {}", number % 100),
            total: number * 7,
        })
        .collect();
    rounds::run(|| {
        let lines: Vec<String> = orders.iter().map(line).collect();
        lines.join("\n").len().to_string()
    });
}
