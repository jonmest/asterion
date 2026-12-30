async fn sum(count: i64) -> i64 {
    let work = |number| tokio::spawn(async move { number * number % 1000 });
    let tasks: Vec<_> = (0..count).map(work).collect();
    let mut sum = 0;
    for task in tasks {
        sum += task.await.expect("a task that does not panic");
    }
    sum
}

fn main() {
    let size = rounds::size() as i64;
    let tokio = tokio::runtime::Runtime::new().expect("a runtime");
    rounds::run(|| tokio.block_on(sum(size)).to_string());
}
