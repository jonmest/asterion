//! Members of groups: what they read, in which order, and what comes again.

use std::ffi::CStr;
use std::time::Duration;

use asterion_runtime_io::race;
use rdkafka::ClientConfig;
use rdkafka::bindings::rd_kafka_header_add;
use rdkafka::message::{BorrowedHeaders, OwnedHeaders};
use rdkafka::producer::{BaseProducer, BaseRecord, Producer as _};
use rdkafka::types::{RDKafkaApiKey, RDKafkaRespErr};
use tokio::time;

use super::common::{self, Server};
use crate::member::Member;
use crate::messages::{Header, Place};
use crate::problems::Problem;

// [PRG-31]
#[test]
fn only_what_is_done_is_told_and_the_rest_comes_again() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["a", "b", "c"])).await?;

        let member = Member::join(&client, common::group("orders")).await?;
        let (first, place) = common::next(&member).await?;
        assert_eq!(first, "a");
        // The next one of the partition waits until the first is done.
        let early = time::timeout(Duration::from_millis(700), common::next(&member)).await;
        assert!(early.is_err());
        assert_eq!(common::done(&server, 0).await?, None);
        member.done(&place, 0);
        common::told(&server, 0, 1).await?;
        assert_eq!(common::next(&member).await?.0, "b");
        member.leave().await;

        let member = Member::join(&client, common::group("orders")).await?;
        let (again, place) = common::next(&member).await?;
        assert_eq!(again, "b");
        member.done(&place, 0);
        // The end of the membership tells what was done right before it.
        member.leave().await;
        assert_eq!(common::done(&server, 0).await?, Some(2));
        Ok(())
    });
}

/// Two members share a topic, and the first one handles a message of each partition when the second
/// one comes. The answer is where the second one begins, and what the servers know to be done there.
async fn second_begins() -> Result<(Place, Option<i64>), Problem> {
    let server = common::server(2)?;
    let client = common::client(&server).await?;
    let keys = ["a", "b", "c", "d", "e", "f"];
    let sent = client.send(common::messages(&keys)).await?;
    let has = |number| sent.iter().any(|place| place.partition == number);
    assert_eq!([0, 1].map(has), [true, true]);

    let first = Member::join(&client, common::group("orders")).await?;
    let places = [common::next(&first).await?.1, common::next(&first).await?.1];
    let second = Member::join(&client, common::group("orders")).await?;
    // The partition stays with the first member while it handles a message of it.
    let early = time::timeout(Duration::from_secs(4), common::next(&second)).await;
    assert_eq!(early.ok(), None);
    for place in &places {
        first.done(place, 0);
    }

    let handle = async {
        while let Ok((_, place)) = common::next(&first).await {
            first.done(&place, 0);
        }
    };
    let send_more = async {
        loop {
            drop(client.send(common::messages(&keys)).await);
            time::sleep(Duration::from_millis(50)).await;
        }
    };
    let others = async { race::unless(handle, send_more).await.unwrap_or_default() };
    let moved = Box::pin(race::unless(common::next(&second), others)).await;
    let Some((_, place)) = moved.transpose()? else {
        panic!("the first member stopped");
    };
    let told = common::done(&server, place.partition).await?;
    first.leave().await;
    second.leave().await;
    Ok((place, told))
}

// [PRG-31]
#[test]
fn a_second_member_gets_a_partition_after_the_message_that_is_being_handled() {
    common::run(async {
        // This server refuses a member that is a little later than the leader of the group, and then
        // forgets the first member, which no real one does. So one in several tries has to do.
        for _ in 0..4 {
            let (place, told) = second_begins().await?;
            // It starts where the first member ended: no message is left out, and none comes twice.
            if told == Some(place.offset) {
                return Ok(());
            }
            assert_eq!((place.offset, told), (0, None), "{place:?}");
        }
        panic!("the second member never began where the first one ended");
    });
}

// [PRG-31]
#[test]
fn a_group_with_the_newest_messages_gets_again_what_it_did_not_finish() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["old", "older"])).await?;
        let member = Member::join(&client, common::newest()).await?;
        // The place where the group begins is noted before anything is read.
        common::told(&server, 0, 2).await?;
        client.send(common::messages(&["a", "b"])).await?;
        assert_eq!(common::next(&member).await?.0, "a");
        member.leave().await;

        client.send(common::messages(&["c"])).await?;
        let member = Member::join(&client, common::newest()).await?;
        for expected in ["a", "b", "c"] {
            let (value, place) = common::next(&member).await?;
            assert_eq!(value, expected);
            member.done(&place, 0);
        }
        member.leave().await;
        Ok(())
    });
}

// [PRG-31]
#[test]
fn two_first_members_begin_with_the_same_newest_messages() {
    common::run(async {
        let server = common::server(2)?;
        let client = common::client(&server).await?;
        let keys = ["a", "b", "c", "d", "e", "f"];
        client.send(common::messages(&keys)).await?;
        // The server waits for more members before it shares out the partitions.
        let first = Member::join(&client, common::newest()).await?;
        let members = [first, Member::join(&client, common::newest()).await?];
        while common::done(&server, 0).await?.is_none() || common::done(&server, 1).await?.is_none()
        {
            time::sleep(Duration::from_millis(50)).await;
        }
        let sent = client.send(common::messages(&keys)).await?;
        let mut came = Vec::new();
        while came.len() < sent.len() {
            for member in &members {
                let given = time::timeout(Duration::from_millis(100), common::next(member)).await;
                if let Ok(given) = given {
                    let (_, place) = given?;
                    member.done(&place, 0);
                    came.push(place);
                }
            }
        }
        let in_order = |mut places: Vec<Place>| {
            places.sort_by_key(|place| (place.partition, place.offset));
            places
        };
        assert_eq!(in_order(came), in_order(sent));
        for member in &members {
            member.leave().await;
        }
        Ok(())
    });
}

// [PRG-31]
#[test]
fn many_messages_come_in_their_order() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        let sent: Vec<String> = (0..5000).map(|number| number.to_string()).collect();
        let records = sent.iter().map(|value| common::message("orders", value));
        client.send(records.collect()).await?;
        let member = Member::join(&client, common::group("orders")).await?;
        let mut came = Vec::new();
        while came.len() < sent.len() {
            let (value, place) = common::next(&member).await?;
            came.push(value);
            member.done(&place, 0);
        }
        assert_eq!(came, sent);
        member.leave().await;
        assert_eq!(common::done(&server, 0).await?, Some(5000));
        Ok(())
    });
}

/// Sends a message with a header whose name has these bytes, as a client in C can.
fn send_with_header(server: &Server, name: &CStr) -> Result<(), Problem> {
    let mut config = ClientConfig::new();
    config.set("bootstrap.servers", server.bootstrap_servers());
    let sender: BaseProducer = config.create().map_err(|error| Problem::of(&error))?;
    let headers = OwnedHeaders::new();
    let native: *const BorrowedHeaders = headers.as_borrowed();
    // SAFETY: `BorrowedHeaders` is the name that `rdkafka` gives the headers of `librdkafka`, which
    // nobody else uses now. The name ends with a zero, and the value has two bytes.
    let error = unsafe {
        rd_kafka_header_add(
            native.cast_mut().cast(),
            name.as_ptr(),
            -1,
            c"no".as_ptr().cast(),
            2,
        )
    };
    assert_eq!(error, RDKafkaRespErr::RD_KAFKA_RESP_ERR_NO_ERROR);
    let record: BaseRecord<'_, str, str> = BaseRecord::to("orders").payload("b").headers(headers);
    let sent = sender.send(record);
    sent.map_err(|(error, _)| Problem::of(&error))?;
    let kept = sender.flush(Duration::from_secs(5));
    kept.map_err(|error| Problem::of(&error))
}

// [PRG-31]
#[test]
fn a_header_whose_name_is_not_utf_8_ends_nothing() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["a"])).await?;
        send_with_header(&server, c"\xE9t\xE9")?;
        let member = Member::join(&client, common::group("orders")).await?;
        let (_, place) = common::next(&member).await?;
        member.done(&place, 0);
        let Some(message) = member.next(0).await?.into_message() else {
            panic!("no message came");
        };
        let expected = [Header {
            name: "\u{FFFD}t\u{FFFD}".to_owned(),
            value: b"no".to_vec(),
        }];
        assert_eq!(message.headers, expected);
        member.leave().await;
        Ok(())
    });
}

// [PRG-31]
#[test]
fn a_message_that_its_task_did_not_get_is_given_again() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["a"])).await?;
        let member = Member::join(&client, common::group("orders")).await?;
        drop(member.next(0).await?);
        assert_eq!(common::next(&member).await?.0, "a");
        member.leave().await;
        Ok(())
    });
}

// [PRG-31]
#[test]
fn a_member_goes_on_after_its_connection_broke() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        let member = Member::join(&client, common::group("orders")).await?;
        for key in [RDKafkaApiKey::Fetch, RDKafkaApiKey::OffsetCommit] {
            // For this error, the server closes the connection without an answer.
            server.request_errors(key, &[RDKafkaRespErr::RD_KAFKA_RESP_ERR__TRANSPORT]);
        }
        client.send(common::messages(&["a"])).await?;
        let (_, place) = common::next(&member).await?;
        member.done(&place, 0);
        common::told(&server, 0, 1).await?;
        member.leave().await;
        Ok(())
    });
}

// [PRG-31]
#[test]
fn a_topic_that_is_not_there_is_named() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        let missing = Problem::NoTopic("invoices".to_owned());
        let sent = client.send(vec![common::message("invoices", "a")]).await;
        assert_eq!(sent, Err(missing.clone()));
        let joined = Member::join(&client, common::group("invoices")).await;
        assert_eq!(joined.err(), Some(missing));
        let long = "a".repeat(600);
        let joined = Member::join(&client, common::group(&long)).await;
        assert_eq!(joined.err(), Some(Problem::NoTopic(long)));
        Ok(())
    });
}

// [PRG-31]
#[test]
fn a_message_that_no_server_took_in_time_says_so() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["a"])).await?;
        let down = server.broker_down(1);
        down.map_err(|error| Problem::of(&error))?;
        let sent = client.send(common::messages(&["b"])).await;
        let Err(Problem::TimedOut(message)) = sent else {
            panic!("a message was kept by no server: {sent:?}");
        };
        assert!(
            message.starts_with("the message was not kept: "),
            "{message}"
        );
        Ok(())
    });
}
