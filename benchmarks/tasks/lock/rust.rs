use std::sync::{Arc, Mutex, PoisonError};

async fn total(times: i64) -> i64 {
    let total = Arc::new(Mutex::new(0));
    let work = |_| {
        let total = Arc::clone(&total);
        tokio::spawn(async move {
            for number in 0..times {
                *total.lock().unwrap_or_else(PoisonError::into_inner) += number % 7;
            }
        })
    };
    let tasks: Vec<_> = (0..100).map(work).collect();
    for task in tasks {
        task.await.expect("a task that does not panic");
    }
    *total.lock().unwrap_or_else(PoisonError::into_inner)
}

fn main() {
    let size = rounds::size() as i64;
    let tokio = tokio::runtime::Runtime::new().expect("a runtime");
    rounds::run(|| tokio.block_on(total(size)).to_string());
}
