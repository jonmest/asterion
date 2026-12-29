//! Servers that answer wrongly, stop in the middle, or never answer.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_database::{Answer, Database, Isolation, Problem, Value};
use asterion_runtime_io::reactor;
use bytes::BytesMut;

use super::actor::{
    Actor, Client, columns, failure, message, pool, ready, row, run, settings, seven,
};
use crate::wire;

const ASK: &str = "select 7 as id";

/// How long a server that never answers waits before it goes away: longer than any test.
const NEVER: Duration = Duration::from_secs(60);

/// A server that answers well once and then says `bytes` and closes the connection. The connection
/// after it is good again.
fn once(bytes: Arc<Mutex<Vec<u8>>>) -> Actor {
    Actor::new(move |client| {
        client.answer()?;
        client.asked()?;
        let bytes = bytes.lock().unwrap().clone();
        client.say(&bytes)
    })
}

/// Whether a problem says that nobody knows whether the statement was done.
fn is_unknown(problem: &Problem) -> bool {
    matches!(problem, Problem::ConnectionLost(_))
}

/// Whether an answer came only because a limit was over.
fn is_late(answer: &Result<Answer, Problem>) -> bool {
    match answer {
        Err(Problem::ConnectionLost(message)) => message.contains(" longer than "),
        Err(Problem::TimedOut(_)) => true,
        _ => false,
    }
}

// [PRG-125], [PRG-126]
#[test]
fn an_answer_that_ends_anywhere_is_a_failure_and_never_half_an_answer() {
    let whole = seven();
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let server = once(Arc::clone(&bytes));
    let pool = server.pool(1, 2000, 2000).unwrap();
    for end in 0..=whole.len() {
        *bytes.lock().unwrap() = whole[..end].to_vec();
        assert_eq!(run(&pool, ASK, vec![]).unwrap().rows, [[Value::Whole(7)]]);
        let answer = run(&pool, ASK, vec![]);
        if end == whole.len() {
            assert_eq!(answer.unwrap().rows, [[Value::Whole(7)]]);
        } else {
            let problem = answer.unwrap_err();
            assert!(is_unknown(&problem), "{end}: {problem:?}");
        }
    }
}

// [PRG-125]
#[test]
fn wrong_bytes_are_a_failure() {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let server = once(Arc::clone(&bytes));
    let pool = server.pool(1, 2000, 2000).unwrap();
    let id = columns(&[("id", 23)]);
    let seven = 7_i32.to_be_bytes();
    let wrong: Vec<Vec<u8>> = vec![
        // Lengths that no message has.
        [b"C", &[0, 0, 0, 3][..]].concat(),
        [b"C", &[0xff; 4][..]].concat(),
        [b"D", &[0xff; 4][..]].concat(),
        [b"T", &[0x7f, 0xff, 0xff, 0xff][..]].concat(),
        // A row with too many and too few values, and one before its columns.
        [id.clone(), row(&[Some(&seven), None]), ready()].concat(),
        [id.clone(), row(&[]), ready()].concat(),
        [row(&[Some(&seven)]), ready()].concat(),
        // A row that says that it has more than it has.
        [
            id.clone(),
            message(b'D', &[0, 1, 0x7f, 0xff, 0xff, 0xff, 1]),
        ]
        .concat(),
        // Messages that do not belong here.
        message(b'R', &[0, 0, 0, 3]),
        message(b'K', &[0; 8]),
        message(b'Z', b"?"),
        message(b'!', b""),
        b"HTTP/1.1 400 Bad Request\r\n\r\n".to_vec(),
    ];
    for wrong in wrong {
        (*bytes.lock().unwrap()).clone_from(&wrong);
        assert!(run(&pool, ASK, vec![]).is_ok());
        let problem = run(&pool, ASK, vec![]).unwrap_err();
        assert!(is_unknown(&problem), "{wrong:?}: {problem:?}");
    }
}

// [PRG-125]
#[test]
fn a_value_that_is_none_of_its_type_is_not_read() {
    let bytes = [
        columns(&[("id", 23), ("name", 25), ("at", 1184)]),
        row(&[Some(&[1]), Some(&[0xff]), Some(&[0; 3])]),
        message(b'C', b"SELECT 1\0"),
        ready(),
    ];
    let server = once(Arc::new(Mutex::new(bytes.concat())));
    let pool = server.pool(1, 2000, 2000).unwrap();
    run(&pool, ASK, vec![]).unwrap();
    let rows = run(&pool, ASK, vec![]).unwrap().rows;
    assert_eq!(rows, [[Value::Unread, Value::Unread, Value::Unread]]);
}

/// Numbers that look random and are the same each time.
struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(below).unwrap()).unwrap()
    }
}

// [PRG-125]
#[test]
fn random_bytes_never_end_the_program_or_take_its_memory() {
    let mut random = Random(0x5eed);
    let whole = [
        seven(),
        failure("ERROR", "22P02", "a \"b\""),
        message(b'A', b"\0\0\0\x01jobs\0text\0"),
        message(b'S', b"name\0value\0"),
        message(b'R', b"\0\0\0\x0aSCRAM-SHA-256\0\0"),
        message(b't', &[0, 1, 0, 0, 0, 23]),
    ]
    .concat();
    for _ in 0..200_000 {
        let mut bytes = whole.clone();
        for _ in 0..=random.next(8) {
            let at = random.next(bytes.len());
            bytes[at] = u8::try_from(random.next(256)).unwrap();
        }
        bytes.truncate(random.next(bytes.len()));
        let mut input = BytesMut::from(bytes.as_slice());
        while let Ok(Some(_)) = wire::next(&mut input) {}
        assert!(input.capacity() <= 4096);
    }
}

// [PRG-125]
#[test]
fn random_bytes_of_a_server_are_a_failure_or_an_answer_in_time() {
    let mut random = Random(0xace);
    let whole = seven();
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let server = once(Arc::clone(&bytes));
    // The server closes the connection after its bytes, so no answer has to wait for a limit.
    let pool = server.pool(1, 20_000, 20_000).unwrap();
    for _ in 0..2000 {
        let mut wrong = whole.clone();
        let at = random.next(wrong.len());
        wrong[at] = u8::try_from(random.next(256)).unwrap();
        (*bytes.lock().unwrap()).clone_from(&wrong);
        // What it says does not matter, only that it says something by itself.
        let answer = run(&pool, ASK, vec![]);
        assert!(!is_late(&answer), "{wrong:?}: {answer:?}");
    }
}

// [PRG-126]
#[test]
fn a_statement_whose_answer_never_comes_may_have_been_done() {
    let server = Actor::new(|client| {
        client.answer()?;
        client.asked()?;
        thread::sleep(NEVER);
        Ok(())
    });
    let pool = server.pool(1, 10_000, 3000).unwrap();
    run(&pool, ASK, vec![]).unwrap();
    let start = Instant::now();
    let problem = run(&pool, ASK, vec![]).unwrap_err();
    let message = "a statement took longer than 3s, and the server did not say whether it \
                   stopped it";
    assert_eq!(problem, Problem::ConnectionLost(message.into()));
    assert!(start.elapsed() < NEVER);
    // Everything waits for `sync` here, but the text comes for the first time: nothing ran.
    let problem = run(&pool, ASK, vec![]);
    assert!(problem.is_ok(), "{problem:?}");
    assert_eq!(server.count("stop"), 1);
}

// [PRG-126]
#[test]
fn a_statement_that_the_server_stopped_or_did_after_all_says_so() {
    let is_done = Arc::new(AtomicUsize::new(0));
    let done = Arc::clone(&is_done);
    let server = Actor::new(move |client| {
        client.answer()?;
        client.asked()?;
        // The client asks to stop the statement when its limit is over, on another connection.
        let before = done.fetch_add(1, Ordering::SeqCst);
        while client.count("stop") <= before {
            thread::sleep(Duration::from_millis(5));
        }
        if before == 0 {
            client.say(&failure("ERROR", "57014", "canceling statement"))?;
            client.say(&ready())?;
        } else {
            client.say(&seven())?;
        }
        client.asked().map(drop)
    });
    let mut settings = settings(server.target(""), 1, 10_000, 3000);
    settings.care.answer = Duration::from_secs(20);
    let pool = pool(settings).unwrap();
    run(&pool, ASK, vec![]).unwrap();
    let late = Problem::TimedOut("a statement took longer than 3s".into());
    assert_eq!(run(&pool, ASK, vec![]), Err(late));
    run(&pool, ASK, vec![]).unwrap();
    assert_eq!(run(&pool, ASK, vec![]).unwrap().rows, [[Value::Whole(7)]]);
}

// [PRG-126]
#[test]
fn a_connection_that_is_lost_before_the_commit_kept_nothing() {
    /// Answers this many statements and then goes away.
    fn leaves_after(count: usize) -> Actor {
        Actor::new(move |client: &mut Client| {
            for _ in 0..count {
                let text = client.asked()?.1;
                let status = if text == "commit" { b"I" } else { b"T" };
                client.say(&message(b'C', b"DONE\0"))?;
                client.say(&message(b'Z', status))?;
            }
            client.asked().map(drop)
        })
    }
    let commit = |count: usize| {
        let server = leaves_after(count);
        let pool = server.pool(1, 1000, 1000).unwrap();
        reactor::tokio().block_on(async {
            let transaction = pool.begin(Isolation::Standard).await?;
            transaction.commit().await
        })
    };
    let begun = commit(0).unwrap_err();
    assert!(matches!(&begun, Problem::NotConnected(why) if why.ends_with("; nothing was kept")));
    assert!(is_unknown(&commit(1).unwrap_err()));
    assert_eq!(commit(2), Ok(()));
}

// [PRG-126]
#[test]
fn the_last_words_of_the_server_are_told() {
    let server = Actor::new(|client| {
        client.answer()?;
        client.asked()?;
        client.say(&failure("FATAL", "57P01", "terminating connection"))
    });
    let pool = server.pool(1, 1000, 1000).unwrap();
    run(&pool, ASK, vec![]).unwrap();
    let message = "the server closed the connection: terminating connection; nothing was kept";
    assert_eq!(
        run(&pool, ASK, vec![]),
        Err(Problem::NotConnected(message.into()))
    );
}

// [PRG-125]
#[test]
fn an_answer_that_is_too_large_ends_only_its_statement() {
    let server = Actor::new(|client| {
        client.answer()?;
        if client.number > 0 {
            return client.answer().map(drop);
        }
        client.asked()?;
        client.say(&columns(&[("text", 25)]))?;
        let long = vec![b'x'; 16 * 1024 * 1024];
        let long = row(&[Some(&long)]);
        let mut sent: io::Result<()> = Ok(());
        for _ in 0..20 {
            sent = sent.and_then(|()| client.say(&long));
        }
        client.say(&failure("ERROR", "57014", "canceling statement"))?;
        client.say(&ready())
    });
    let mut settings = settings(server.target(""), 1, 1000, 20_000);
    // The rest of 320 MiB comes first, which takes longer on a busy machine.
    settings.care.answer = Duration::from_secs(15);
    let pool = pool(settings).unwrap();
    run(&pool, ASK, vec![]).unwrap();
    let Err(Problem::TooLarge {
        most_bytes,
        message,
    }) = run(&pool, ASK, vec![])
    else {
        panic!("another answer");
    };
    assert_eq!(most_bytes, 256 * 1024 * 1024);
    assert!(message.ends_with("the statement was stopped"), "{message}");
    assert_eq!(server.count("stop"), 1);
    assert!(run(&pool, ASK, vec![]).is_ok());
}
