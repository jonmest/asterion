//! Many messages at once, and topics that are read without a group.

use std::time::{Duration, Instant};

use super::common;
use crate::member::Member;
use crate::messages::Received;
use crate::reader::{Reader, Wanted};
use crate::settings::Start;

const NO_TIME: Duration = Duration::ZERO;

/// The texts of messages, and their places.
fn texts(messages: Vec<Received>) -> Vec<String> {
    let text = |value: Option<Vec<u8>>| String::from_utf8(value.unwrap_or_default());
    let texts = messages.into_iter().map(|one| text(one.value));
    texts.map(Result::unwrap_or_default).collect()
}

// [PRG-230]
#[test]
fn a_batch_is_full_or_has_what_came_in_time() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client
            .send(common::messages(&["a", "b", "c", "d", "e"]))
            .await?;
        let member = Member::join(&client, common::group("orders")).await?;
        let first = member.next_batch(0, 3, Duration::from_secs(60)).await?;
        let first = first.into_messages();
        assert_eq!(first.len(), 3);
        let begun = Instant::now();
        let place = first.last().map(|one| one.place.clone());
        assert_eq!(texts(first), ["a", "b", "c"]);
        if let Some(place) = place {
            member.done(&place, 0);
        }
        let rest = member.next_batch(0, 3, Duration::from_millis(300)).await?;
        let rest = rest.into_messages();
        assert!(
            begun.elapsed() >= Duration::from_millis(300),
            "it waited for a third one"
        );
        assert_eq!(texts(rest.clone()), ["d", "e"]);

        // The first one is done, and the other one comes again, without a wait for more.
        if let Some(first) = rest.first() {
            member.done(&first.place, 0);
        }
        member.again(rest.into_iter().skip(1).collect(), NO_TIME, 0);
        let again = member.next_batch(0, 3, Duration::from_secs(60)).await?;
        assert_eq!(texts(again.into_messages()), ["e"]);
        member.leave().await;
        Ok(())
    });
}

// [PRG-230]
#[test]
fn a_batch_that_nobody_gets_is_given_again_and_a_program_that_stops_begins_none() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["a", "b"])).await?;
        let member = Member::join(&client, common::group("orders")).await?;
        drop(member.next_batch(0, 2, NO_TIME).await?);
        assert_eq!(member.count_in_work(), 0);
        let batch = member.next_batch(0, 2, NO_TIME).await?;
        assert_eq!(member.count_in_work(), 2);
        assert_eq!(texts(batch.into_messages()), ["a", "b"]);
        member.leave().await;
        Ok(())
    });
}

// [PRG-231]
#[test]
fn a_reader_gets_what_was_there_and_one_that_follows_gets_the_rest() {
    common::run(async {
        let server = common::server(2)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["a", "b", "c"])).await?;
        let wanted = |is_endless| Wanted {
            topic: "orders".to_owned(),
            from: Start::Oldest,
            is_endless,
        };
        let follows = Reader::open(&client, wanted(true)).await?;
        let reads = Reader::open(&client, wanted(false)).await?;
        client.send(common::messages(&["d"])).await?;
        let mut read = Vec::new();
        while let Some(message) = reads.next().await?.into_message() {
            read.push(message);
        }
        let mut read = texts(read);
        read.sort();
        assert_eq!(read, ["a", "b", "c"]);

        // One step says that everything came, and `d` can come before it or after it.
        let mut steps = Vec::new();
        for _ in 0..5 {
            steps.push(follows.next().await?.into_message());
        }
        assert_eq!(steps.iter().filter(|step| step.is_none()).count(), 1);
        let mut all = texts(steps.into_iter().flatten().collect());
        all.sort();
        assert_eq!(all, ["a", "b", "c", "d"]);
        Ok(())
    });
}

// [PRG-231]
#[test]
fn a_reader_of_a_topic_without_messages_is_at_the_end_at_once() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["a"])).await?;
        let reader = Reader::open(
            &client,
            Wanted {
                topic: "orders".to_owned(),
                from: Start::Newest,
                is_endless: false,
            },
        );
        assert_eq!(reader.await?.next().await?.into_message(), None);
        Ok(())
    });
}
