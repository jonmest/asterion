struct Order {
    total: i64,
    is_paid: bool,
}

fn income(orders: &[Order]) -> i64 {
    let mut sum = 0;
    for order in orders {
        if order.is_paid {
            sum += order.total * 2;
        }
    }
    sum
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 1000);
    let order = |number| Order {
        total: number,
        is_paid: number % 3 != 0,
    };
    let orders: Vec<Order> = numbers.into_iter().map(order).collect();
    rounds::run(|| income(&orders).to_string());
}
