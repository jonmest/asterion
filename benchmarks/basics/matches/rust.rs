enum Shape {
    Circle { radius: i64 },
    Square { side: i64 },
    Rectangle { width: i64, height: i64 },
    Nothing,
}

fn area(shape: &Shape) -> i64 {
    match shape {
        Shape::Circle { radius } => radius * radius * 3,
        Shape::Square { side } => side * side,
        Shape::Rectangle { width, height } => width * height,
        Shape::Nothing => 0,
    }
}

fn shape(number: i64) -> Shape {
    let length = number % 100;
    match number % 4 {
        0 => Shape::Circle { radius: length },
        1 => Shape::Square { side: length },
        2 => Shape::Rectangle {
            width: length,
            height: 2,
        },
        _ => Shape::Nothing,
    }
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 100000);
    let shapes: Vec<Shape> = numbers.into_iter().map(shape).collect();
    rounds::run(|| shapes.iter().map(area).sum::<i64>().to_string());
}
