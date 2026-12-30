//! What the server that `librdkafka` plays does not have: finding messages by time, and transactions.
//! These run only when `ASTERION_TEST_KAFKA` holds the address of a real server, such as
//! `plaintext://127.0.0.1:9092`, with a topic
//! `asterion-test-client` that has several partitions.

use std::env;
use std::process;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rdkafka::ClientConfig;
use rdkafka::consumer::{BaseConsumer, Consumer as _};
use rdkafka::metadata::MetadataTopic;
use rdkafka::producer::{BaseProducer, BaseRecord, Producer as _};
use rdkafka::topic_partition_list::{Offset, TopicPartitionList};
use tokio::time;

use super::common;
use crate::blocking;
use crate::client::{Client, topics};
use crate::member::{Done, Member};
use crate::messages::Record;
use crate::problems::Problem;
use crate::settings::{Group, Login, Settings, Start};

const TOPIC: &str = "asterion-test-client";

fn servers() -> Option<String> {
    env::var("ASTERION_TEST_KAFKA").ok()
}

async fn client(servers: &str) -> Result<Client, Problem> {
    let limit = Duration::from_secs(10);
    Client::open(
        Settings::new(servers, Login::Nobody, limit)?,
        Arc::default(),
    )
    .await
}

/// A group of this test that nobody used before.
fn group(name: &str, start: Start) -> Group {
    Group {
        name: format!("asterion-{name}-{}", process::id()),
        topics: vec![TOPIC.to_owned()],
        start,
        within: Duration::from_secs(60),
        set_aside: None,
        silence: Duration::from_secs(10),
    }
}

/// Messages of this test, one for each of some keys, so that they are in several partitions.
fn some(kind: &str) -> Vec<Record> {
    let values = (0..10).map(|number| format!("{kind}-{}-{number}", process::id()));
    values.map(|value| common::message(TOPIC, &value)).collect()
}

/// Reads until as many messages of this kind came as `some` makes, and checks that none of the other
/// kind did.
async fn only(member: &Member, wanted: &str, other: &str) -> Result<(), Problem> {
    let of = |kind: &str| format!("{kind}-{}-", process::id());
    let mut left = 10;
    while left > 0 {
        let (value, place) = common::next(member).await?;
        assert!(!value.starts_with(&of(other)), "{value} came");
        left -= usize::from(value.starts_with(&of(wanted)));
        member.done(&place, 0);
    }
    Ok(())
}

// [PRG-31]
#[test]
fn a_group_can_begin_with_the_messages_since_a_time() {
    let Some(servers) = servers() else {
        return;
    };
    common::run(async {
        let client = client(&servers).await?;
        client.send(some("early")).await?;
        time::sleep(Duration::from_millis(50)).await;
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.unwrap_or_default().as_millis();
        let start = Start::Since(i64::try_from(now).unwrap_or(i64::MAX));
        time::sleep(Duration::from_millis(50)).await;
        client.send(some("late")).await?;
        let member = Member::join(&client, group("since", start)).await?;
        only(&member, "late", "early").await?;
        member.leave().await;
        Ok(())
    });
}

/// Something that sends a message to every partition, in a transaction which it does not end.
fn open_transaction(servers: &str) -> Result<BaseProducer, Problem> {
    let of = |error| Problem::of(&error);
    let mut config = ClientConfig::new();
    config
        .set(
            "bootstrap.servers",
            servers.trim_start_matches("plaintext://"),
        )
        .set("transactional.id", format!("asterion-{}", process::id()));
    let sender: BaseProducer = config.create().map_err(of)?;
    let limit = Duration::from_secs(20);
    sender.init_transactions(limit).map_err(of)?;
    sender.begin_transaction().map_err(of)?;
    let found = sender
        .client()
        .fetch_metadata(Some(TOPIC), limit)
        .map_err(of)?;
    let partitions = found.topics().iter().flat_map(MetadataTopic::partitions);
    for partition in partitions {
        let record: BaseRecord<'_, str, str> = BaseRecord::to(TOPIC).payload("taken back");
        let sent = sender.send(record.partition(partition.id()));
        sent.map_err(|(error, _)| of(error))?;
    }
    sender.flush(limit).map_err(of)?;
    Ok(sender)
}

/// Waits until the servers know a place of the group in every partition.
async fn placed(servers: &str, group: &Group) -> Result<(), Problem> {
    let mut config = ClientConfig::new();
    config
        .set(
            "bootstrap.servers",
            servers.trim_start_matches("plaintext://"),
        )
        .set("group.id", &group.name);
    let asker: BaseConsumer = config.create().map_err(|error| Problem::of(&error))?;
    blocking::run(move || {
        let limit = Duration::from_secs(5);
        loop {
            let found = asker.fetch_metadata(Some(TOPIC), limit);
            let count = found
                .ok()
                .and_then(|found| Some(found.topics().first()?.partitions().len()));
            let mut wanted = TopicPartitionList::new();
            wanted.add_partition_range(
                TOPIC,
                0,
                i32::try_from(count.unwrap_or(1)).unwrap_or(1) - 1,
            );
            let known = asker.committed_offsets(wanted, limit);
            let has_place = |known: TopicPartitionList| {
                let mut known = known.elements().into_iter();
                known.all(|one| matches!(one.offset(), Offset::Offset(_)))
            };
            if known.is_ok_and(has_place) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(50));
        }
    })
    .await
}

// [PRG-31]
#[test]
fn the_newest_messages_begin_behind_a_transaction_that_is_still_open() {
    let Some(servers) = servers() else {
        return;
    };
    common::run(async {
        let client = client(&servers).await?;
        let address = servers.clone();
        let transaction = blocking::run(move || open_transaction(&address)).await?;
        client.send(some("before")).await?;
        let newest = group("newest", Start::Newest);
        let member = Member::join(&client, newest.clone()).await?;
        placed(&servers, &newest).await?;
        client.send(some("after")).await?;
        // Nothing comes before the transaction is over.
        let early = time::timeout(Duration::from_secs(1), common::next(&member)).await;
        assert!(early.is_err());
        let ended = blocking::run(move || {
            let ended = transaction.abort_transaction(Duration::from_secs(20));
            ended.map_err(|error| Problem::of(&error))
        });
        ended.await?;
        only(&member, "after", "before").await?;
        member.leave().await;
        Ok(())
    });
}

// [PRG-133]
#[test]
fn a_topic_has_places_for_its_beginning_and_its_end() {
    let Some(servers) = servers() else {
        return;
    };
    common::run(async {
        let client = client(&servers).await?;
        let sender = client.sender().await;
        let asked = blocking::run(move || {
            let limit = Duration::from_secs(5);
            let missing = || Problem::refused("no answer".to_owned());
            let all = topics::partitions(&sender, TOPIC, limit)?;
            let ask = |wanted| topics::places(&sender, &all, wanted, limit).ok_or_else(missing);
            Ok((ask(topics::Wanted::First)?, ask(topics::Wanted::End)?))
        });
        let (firsts, ends) = asked.await?;
        assert_eq!(firsts.len(), ends.len());
        let in_order =
            |first: &Done, end: &Done| first.partition == end.partition && first.next <= end.next;
        assert!(
            firsts
                .iter()
                .zip(&ends)
                .all(|(first, end)| in_order(first, end))
        );
        Ok(())
    });
}
