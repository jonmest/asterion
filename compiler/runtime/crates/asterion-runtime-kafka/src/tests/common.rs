//! What the tests need around the client: the server, messages, and groups.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_io::reactor;
use rdkafka::ClientConfig;
use rdkafka::consumer::{BaseConsumer, Consumer as _};
use rdkafka::mocking::MockCluster;
use rdkafka::producer::DefaultProducerContext;
use rdkafka::topic_partition_list::{Offset, TopicPartitionList};
use tokio::time;

use crate::blocking;
use crate::client::Client;
use crate::member::Member;
use crate::messages::{Place, Record};
use crate::problems::Problem;
use crate::settings::{Group, Login, Settings, Start};

pub(super) type Server = MockCluster<'static, DefaultProducerContext>;

/// Runs a test on the reactor, for at most 100 seconds.
pub(super) fn run(test: impl Future<Output = Result<(), Problem>>) {
    let ended = reactor::tokio()
        .block_on(async { time::timeout(Duration::from_secs(100), Box::pin(test)).await });
    assert_eq!(ended.ok(), Some(Ok(())));
}

/// A server with a topic `orders`.
pub(super) fn server(partitions: i32) -> Result<Server, Problem> {
    let server = MockCluster::new(1).map_err(|error| Problem::of(&error))?;
    let made = server.create_topic("orders", partitions, 1);
    made.map_err(|error| Problem::of(&error))?;
    Ok(server)
}

pub(super) async fn client(server: &Server) -> Result<Client, Problem> {
    let servers = format!("plaintext://{}", server.bootstrap_servers());
    let settings = Settings::new(&servers, Login::Nobody, Duration::from_secs(4))?;
    Client::open(settings, Arc::default()).await
}

/// What a client had to say since this was asked last, a line for each.
pub(super) fn said(client: &Client) -> Vec<String> {
    let mut said = Vec::new();
    while let Some(notice) = client.notices.next_now() {
        said.push(notice.to_string());
    }
    said
}

/// A message with its value as its key.
pub(super) fn message(topic: &str, value: &str) -> Record {
    Record {
        topic: topic.to_owned(),
        key: Some(value.as_bytes().to_vec()),
        value: Some(value.as_bytes().to_vec()),
        headers: Vec::new(),
    }
}

pub(super) fn messages(values: &[&str]) -> Vec<Record> {
    values
        .iter()
        .map(|value| message("orders", value))
        .collect()
}

pub(super) fn group(topic: &str) -> Group {
    Group {
        name: "billing".to_owned(),
        topics: vec![topic.to_owned()],
        start: Start::Oldest,
        // The server of the tests waits as long before it shares out partitions again.
        within: Duration::from_secs(60),
        set_aside: None,
        silence: Duration::from_secs(3),
    }
}

/// A group that begins with the messages that are sent after its first member came.
pub(super) fn newest() -> Group {
    Group {
        start: Start::Newest,
        ..group("orders")
    }
}

/// The text of the next message of a member, and its place.
pub(super) async fn next(member: &Member) -> Result<(String, Place), Problem> {
    let message = member.next(0).await?.into_message();
    let message = message.ok_or_else(|| Problem::refused("no message".to_owned()))?;
    let value = message.value.unwrap_or_default();
    Ok((String::from_utf8_lossy(&value).into_owned(), message.place))
}

/// What the servers know to be done of a partition: the number of the first message that is not.
pub(super) async fn done(server: &Server, partition: i32) -> Result<Option<i64>, Problem> {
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
pub(super) async fn told(server: &Server, partition: i32, offset: i64) -> Result<(), Problem> {
    while done(server, partition).await? != Some(offset) {
        time::sleep(Duration::from_millis(50)).await;
    }
    Ok(())
}
