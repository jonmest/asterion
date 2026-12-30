fn matching(names: &[String], wanted: &str) -> i64 {
    let mut sum = 0;
    for name in names {
        if name == wanted {
            sum += 1;
        }
        if name.as_str() < wanted {
            sum += 2;
        }
        if name.starts_with("image 1") {
            sum += 3;
        }
        if name.ends_with(".png") {
            sum += 4;
        }
        if name.contains("77") {
            sum += 5;
        }
    }
    sum
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 10_000);
    let name = |number| {
        format!(
            "image {number}.{}",
            if number % 3 == 0 { "png" } else { "jpeg" }
        )
    };
    let names: Vec<String> = numbers.into_iter().map(name).collect();
    rounds::run(|| matching(&names, "image 4242.png").to_string());
}
