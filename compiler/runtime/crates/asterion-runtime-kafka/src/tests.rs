//! Sending and reading against the server that `librdkafka` plays for tests, in the protocol of
//! Kafka.

use std::ffi::CStr;
use std::future::Future;
use std::time::Duration;

use asterion_runtime_io::{race, reactor};
use rdkafka::ClientConfig;
use rdkafka::bindings::rd_kafka_header_add;
use rdkafka::consumer::{BaseConsumer, Consumer as _};
use rdkafka::message::{BorrowedHeaders, OwnedHeaders};
use rdkafka::mocking::MockCluster;
use rdkafka::producer::{BaseProducer, BaseRecord, DefaultProducerContext, Producer as _};
use rdkafka::topic_partition_list::{Offset, TopicPartitionList};
use rdkafka::types::{RDKafkaApiKey, RDKafkaRespErr};
use tokio::time;

use crate::blocking;
use crate::client::Client;
use crate::member::Member;
use crate::messages::{Header, Place, Record};
use crate::problems::Problem;
use crate::settings::{Group, Login, Settings};

type Server = MockCluster<'static, DefaultProducerContext>;

/// Runs a test on the reactor, for at most 100 seconds.
fn run(test: impl Future<Output = Result<(), Problem>>) {
    let ended = reactor::tokio()
        .block_on(async { time::timeout(Duration::from_secs(100), Box::pin(test)).await });
    assert_eq!(ended.ok(), Some(Ok(())));
}

/// A server with a topic `orders`.
fn server(partitions: i32) -> Result<Server, Problem> {
    let server = MockCluster::new(1).map_err(|error| Problem::of(&error))?;
    let made = server.create_topic("orders", partitions, 1);
    made.map_err(|error| Problem::of(&error))?;
    Ok(server)
}

async fn client(server: &Server) -> Result<Client, Problem> {
    let servers = format!("plaintext://{}", server.bootstrap_servers());
    Client::open(Settings::new(
        &servers,
        Login::Nobody,
        Duration::from_secs(4),
    )?)
    .await
}

/// A message with its value as its key.
fn message(topic: &str, value: &str) -> Record {
    Record {
        topic: topic.to_owned(),
        key: Some(value.as_bytes().to_vec()),
        value: Some(value.as_bytes().to_vec()),
        headers: Vec::new(),
    }
}

fn messages(values: &[&str]) -> Vec<Record> {
    values
        .iter()
        .map(|value| message("orders", value))
        .collect()
}

fn group(topic: &str) -> Group {
    Group {
        name: "billing".to_owned(),
        topics: vec![topic.to_owned()],
        from_oldest: true,
        // The server of the tests waits as long before it shares out partitions again.
        silence: Duration::from_secs(3),
    }
}

/// A group that begins with the messages that are sent after its first member came.
fn newest() -> Group {
    Group {
        from_oldest: false,
        ..group("orders")
    }
}

/// The text of the next message of a member, and its place.
async fn next(member: &Member) -> Result<(String, Place), Problem> {
    let message = member.next().await?.into_message();
    let message = message.ok_or_else(|| Problem::refused("no message".to_owned()))?;
    let value = message.value.unwrap_or_default();
    Ok((String::from_utf8_lossy(&value).into_owned(), message.place))
}

/// What the servers know to be done of a partition: the number of the first message that is not.
async fn done(server: &Server, partition: i32) -> Result<Option<i64>, Problem> {
    let servers = server.bootstrap_servers();
    blocking::run(move || {
        let of = |error| Problem::of(&error);
        let mut config = ClientConfig::new();
        config
            .set("bootstrap.servers", servers)
            .set("group.id", "billing");
        let asker: BaseConsumer = config.create().map_err(of)?;
        let mut wanted = TopicPartitionList::new();
        wanted.add_partition("orders", partition);
        let answer = asker.committed_offsets(wanted, Duration::from_secs(5));
        let answer = answer.map_err(of)?;
        let found = answer.find_partition("orders", partition);
        let offset = found.map(|found| found.offset());
        Ok(if let Some(Offset::Offset(offset)) = offset {
            Some(offset)
        } else {
            None
        })
    })
    .await
}

/// Waits until the servers know that everything before `offset` is done.
async fn told(server: &Server, partition: i32, offset: i64) -> Result<(), Problem> {
    while done(server, partition).await? != Some(offset) {
        time::sleep(Duration::from_millis(50)).await;
    }
    Ok(())
}

// [PRG-31]
#[test]
fn only_what_is_done_is_told_and_the_rest_comes_again() {
    run(async {
        let server = server(1)?;
        let client = client(&server).await?;
        client.send(messages(&["a", "b", "c"])).await?;

        let member = Member::join(&client, group("orders")).await?;
        let (first, place) = next(&member).await?;
        assert_eq!(first, "a");
        // The next one of the partition waits until the first is done.
        let early = time::timeout(Duration::from_millis(700), next(&member)).await;
        assert!(early.is_err());
        assert_eq!(done(&server, 0).await?, None);
        member.done(&place);
        told(&server, 0, 1).await?;
        assert_eq!(next(&member).await?.0, "b");
        member.leave().await;

        let member = Member::join(&client, group("orders")).await?;
        let (again, place) = next(&member).await?;
        assert_eq!(again, "b");
        member.done(&place);
        // The end of the membership tells what was done right before it.
        member.leave().await;
        assert_eq!(done(&server, 0).await?, Some(2));
        Ok(())
    });
}

/// Two members share a topic, and the first one handles a message of each partition when the second
/// one comes. The answer is where the second one begins, and what the servers know to be done there.
async fn second_begins() -> Result<(Place, Option<i64>), Problem> {
    let server = server(2)?;
    let client = client(&server).await?;
    let keys = ["a", "b", "c", "d", "e", "f"];
    let sent = client.send(messages(&keys)).await?;
    let has = |number| sent.iter().any(|place| place.partition == number);
    assert_eq!([0, 1].map(has), [true, true]);

    let first = Member::join(&client, group("orders")).await?;
    let places = [next(&first).await?.1, next(&first).await?.1];
    let second = Member::join(&client, group("orders")).await?;
    // The partition stays with the first member while it handles a message of it.
    let early = time::timeout(Duration::from_secs(4), next(&second)).await;
    assert_eq!(early.ok(), None);
    for place in &places {
        first.done(place);
    }

    let handle = async {
        while let Ok((_, place)) = next(&first).await {
            first.done(&place);
        }
    };
    let send_more = async {
        loop {
            drop(client.send(messages(&keys)).await);
            time::sleep(Duration::from_millis(50)).await;
        }
    };
    let others = async { race::unless(handle, send_more).await.unwrap_or_default() };
    let moved = Box::pin(race::unless(next(&second), others)).await;
    let Some((_, place)) = moved.transpose()? else {
        panic!("the first member stopped");
    };
    let told = done(&server, place.partition).await?;
    first.leave().await;
    second.leave().await;
    Ok((place, told))
}

// [PRG-31]
#[test]
fn a_second_member_gets_a_partition_after_the_message_that_is_being_handled() {
    run(async {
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
    run(async {
        let server = server(1)?;
        let client = client(&server).await?;
        client.send(messages(&["old", "older"])).await?;
        let member = Member::join(&client, newest()).await?;
        // The place where the group begins is noted before anything is read.
        told(&server, 0, 2).await?;
        client.send(messages(&["a", "b"])).await?;
        assert_eq!(next(&member).await?.0, "a");
        member.leave().await;

        client.send(messages(&["c"])).await?;
        let member = Member::join(&client, newest()).await?;
        for expected in ["a", "b", "c"] {
            let (value, place) = next(&member).await?;
            assert_eq!(value, expected);
            member.done(&place);
        }
        member.leave().await;
        Ok(())
    });
}

// [PRG-31]
#[test]
fn two_first_members_begin_with_the_same_newest_messages() {
    run(async {
        let server = server(2)?;
        let client = client(&server).await?;
        let keys = ["a", "b", "c", "d", "e", "f"];
        client.send(messages(&keys)).await?;
        // The server waits for more members before it shares out the partitions.
        let first = Member::join(&client, newest()).await?;
        let members = [first, Member::join(&client, newest()).await?];
        while done(&server, 0).await?.is_none() || done(&server, 1).await?.is_none() {
            time::sleep(Duration::from_millis(50)).await;
        }
        let sent = client.send(messages(&keys)).await?;
        let mut came = Vec::new();
        while came.len() < sent.len() {
            for member in &members {
                let given = time::timeout(Duration::from_millis(100), next(member)).await;
                if let Ok(given) = given {
                    let (_, place) = given?;
                    member.done(&place);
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
    run(async {
        let server = server(1)?;
        let client = client(&server).await?;
        let sent: Vec<String> = (0..5000).map(|number| number.to_string()).collect();
        let records = sent.iter().map(|value| message("orders", value));
        client.send(records.collect()).await?;
        let member = Member::join(&client, group("orders")).await?;
        let mut came = Vec::new();
        while came.len() < sent.len() {
            let (value, place) = next(&member).await?;
            came.push(value);
            member.done(&place);
        }
        assert_eq!(came, sent);
        member.leave().await;
        assert_eq!(done(&server, 0).await?, Some(5000));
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
    run(async {
        let server = server(1)?;
        let client = client(&server).await?;
        client.send(messages(&["a"])).await?;
        send_with_header(&server, c"\xE9t\xE9")?;
        let member = Member::join(&client, group("orders")).await?;
        let (_, place) = next(&member).await?;
        member.done(&place);
        let Some(message) = member.next().await?.into_message() else {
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
    run(async {
        let server = server(1)?;
        let client = client(&server).await?;
        client.send(messages(&["a"])).await?;
        let member = Member::join(&client, group("orders")).await?;
        drop(member.next().await?);
        assert_eq!(next(&member).await?.0, "a");
        member.leave().await;
        Ok(())
    });
}

// [PRG-31]
#[test]
fn a_member_goes_on_after_its_connection_broke() {
    run(async {
        let server = server(1)?;
        let client = client(&server).await?;
        let member = Member::join(&client, group("orders")).await?;
        for key in [RDKafkaApiKey::Fetch, RDKafkaApiKey::OffsetCommit] {
            // For this error, the server closes the connection without an answer.
            server.request_errors(key, &[RDKafkaRespErr::RD_KAFKA_RESP_ERR__TRANSPORT]);
        }
        client.send(messages(&["a"])).await?;
        let (_, place) = next(&member).await?;
        member.done(&place);
        told(&server, 0, 1).await?;
        member.leave().await;
        Ok(())
    });
}

// [PRG-31]
#[test]
fn a_topic_that_is_not_there_is_named() {
    run(async {
        let server = server(1)?;
        let client = client(&server).await?;
        let missing = Problem::NoTopic("invoices".to_owned());
        let sent = client.send(vec![message("invoices", "a")]).await;
        assert_eq!(sent, Err(missing.clone()));
        let joined = Member::join(&client, group("invoices")).await;
        assert_eq!(joined.err(), Some(missing));
        let long = "a".repeat(600);
        let joined = Member::join(&client, group(&long)).await;
        assert_eq!(joined.err(), Some(Problem::NoTopic(long)));
        Ok(())
    });
}

// [PRG-31]
#[test]
fn a_message_that_no_server_took_in_time_says_so() {
    run(async {
        let server = server(1)?;
        let client = client(&server).await?;
        client.send(messages(&["a"])).await?;
        let down = server.broker_down(1);
        down.map_err(|error| Problem::of(&error))?;
        let sent = client.send(messages(&["b"])).await;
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
