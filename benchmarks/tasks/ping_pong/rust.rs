use tokio::sync::mpsc;

async fn last_answer(count: usize) -> Option<i64> {
    let (questions, mut asked) = mpsc::channel(1);
    let (answers, mut answered) = mpsc::channel(1);
    tokio::spawn(async move {
        while let Some(number) = asked.recv().await {
            let answer: i64 = number * 3 % 1000003 + 1;
            if answers.send(answer).await.is_err() {
                return;
            }
        }
    });
    let mut number = 1;
    for _ in 0..count {
        questions.send(number).await.ok()?;
        number = answered.recv().await?;
    }
    Some(number)
}

fn main() {
    let size = rounds::size();
    let tokio = tokio::runtime::Runtime::new().expect("a runtime");
    rounds::run(|| {
        let answer = tokio.block_on(last_answer(size));
        answer
            .expect("nobody closes a channel too early")
            .to_string()
    });
}
