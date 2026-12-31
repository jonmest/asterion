//! What sends messages: how it begins, what the servers refuse, and what is left at its end.

use std::future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use asterion_runtime_io::race;
use rdkafka::types::{RDKafkaApiKey, RDKafkaRespErr};
use tokio::time;

use super::common;
use crate::client::Client;
use crate::problems::Problem;
use crate::settings::{Login, Settings};

// [PRG-133]
#[test]
fn a_message_that_is_too_large_names_the_topic_and_its_size() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        let refused = RDKafkaRespErr::RD_KAFKA_RESP_ERR_MSG_SIZE_TOO_LARGE;
        server.request_errors(RDKafkaApiKey::Produce, &[refused]);
        let sent = client
            .send(vec![common::message("orders", &"a".repeat(100_000))])
            .await;
        assert_eq!(
            sent.err(),
            Some(Problem::TooLarge {
                topic: "orders".to_owned(),
                size: 200_000,
            })
        );
        // The client goes on.
        client.send(common::messages(&["b"])).await?;
        Ok(())
    });
}

// [PRG-133]
#[test]
fn connecting_waits_for_servers_that_are_not_there_yet() {
    common::run(async {
        let server = common::server(1)?;
        let down = server.broker_down(1);
        down.map_err(|error| Problem::of(&error))?;
        let begun = Instant::now();
        let comes = async {
            time::sleep(Duration::from_millis(2500)).await;
            server.broker_up(1).ok();
            future::pending::<()>().await;
        };
        let Some(client) = race::unless(common::client(&server), comes).await else {
            panic!("waiting for ever ended");
        };
        assert!(begun.elapsed() >= Duration::from_millis(2500));
        let client = client?;
        let said = common::said(&client);
        assert!(
            matches!(&said[..], [line] if line.contains("no server answers yet")
                && line.contains("the connection was refused")),
            "{said:?}"
        );
        client.send(common::messages(&["a"])).await?;
        Ok(())
    });
}

// [PRG-133]
#[test]
fn servers_that_never_come_are_a_failure_when_the_time_is_up() {
    common::run(async {
        let servers = "plaintext://127.0.0.1:1";
        let settings = Settings::new(servers, Login::Nobody, Duration::from_secs(3))?;
        let begun = Instant::now();
        let opened = Client::open(settings, Arc::default()).await.err();
        assert!(begun.elapsed() >= Duration::from_secs(3));
        let text =
            "127.0.0.1:1: nothing is listening there, so the connection was refused".to_owned();
        assert_eq!(opened, Some(Problem::NotConnected(text)));
        Ok(())
    });
}

/// What a client said about messages that were left at its end.
fn left(client: &Client) -> Option<String> {
    let mut said = common::said(client).into_iter();
    said.find(|line| line.contains("the connection ends"))
}

// [PRG-134]
#[test]
fn a_message_that_no_task_waits_for_is_sent_at_the_end_or_a_line_says_that_it_is_not() {
    common::run(async {
        let server = common::server(1)?;
        let first = common::client(&server).await?;
        // The task that sends is cancelled before the servers answer.
        let late = Duration::from_millis(500);
        server
            .broker_round_trip_time(1, late)
            .map_err(|error| Problem::of(&error))?;
        let sent = time::timeout(late / 5, first.send(common::messages(&["a"]))).await;
        assert!(sent.is_err());
        first.close().await;
        assert_eq!(left(&first), None);

        let second = common::client(&server).await?;
        let down = server.broker_down(1);
        down.map_err(|error| Problem::of(&error))?;
        let sent = time::timeout(late / 5, second.send(common::messages(&["b"]))).await;
        assert!(sent.is_err());
        let begun = Instant::now();
        second.close().await;
        assert!(begun.elapsed() < Duration::from_secs(5));
        let said = left(&second).unwrap_or_default();
        assert!(
            said.contains("some messages may be lost") && said.contains("messages=1"),
            "{said}"
        );
        Ok(())
    });
}
