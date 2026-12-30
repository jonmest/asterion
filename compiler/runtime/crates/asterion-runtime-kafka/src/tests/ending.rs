//! Messages that are tried again, and members that end while one is in work.

use std::time::{Duration, Instant};

use rdkafka::types::{RDKafkaApiKey, RDKafkaRespErr};
use tokio::time;

use super::common;
use crate::member::Member;
use crate::messages::Received;
use crate::problems::Problem;

/// The next message of a member, as the program gets it.
async fn received(member: &Member) -> Result<Received, Problem> {
    let message = member.next(0).await?.into_message();
    message.ok_or_else(|| Problem::refused("no message".to_owned()))
}

// [PRG-132]
#[test]
fn a_message_that_is_tried_again_comes_first_and_holds_up_nothing_else() {
    common::run(async {
        let server = common::server(2)?;
        let client = common::client(&server).await?;
        let keys = ["a", "b", "c", "d", "e", "f", "a", "b", "c", "d", "e", "f"];
        let sent = client.send(common::messages(&keys)).await?;
        let member = Member::join(&client, common::group("orders")).await?;
        let sick = received(&member).await?;
        let place = sick.place.clone();
        let wait = Duration::from_secs(1);
        let begun = Instant::now();
        member.again(vec![sick], wait, 0);

        // Every message of the other partition comes meanwhile, and none of this one.
        let others = sent
            .iter()
            .filter(|other| other.partition != place.partition);
        for expected in others {
            let (_, came) = common::next(&member).await?;
            assert_eq!(&came, expected);
            member.done(&came, 0);
        }
        assert!(begun.elapsed() < wait);
        let same = sent
            .iter()
            .filter(|other| other.partition == place.partition);
        for expected in same {
            let (_, came) = common::next(&member).await?;
            assert!(begun.elapsed() >= wait);
            assert_eq!(&came, expected);
            member.done(&came, 0);
        }
        member.leave().await;
        Ok(())
    });
}

// [PRG-132]
#[test]
fn a_member_that_leaves_does_not_wait_for_the_next_try() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["a"])).await?;
        let member = Member::join(&client, common::group("orders")).await?;
        member.again(vec![received(&member).await?], Duration::from_secs(3600), 0);
        let begun = Instant::now();
        member.finish();
        member.finished().await;
        assert!(begun.elapsed() < Duration::from_secs(5));
        // It is not done, so it comes again.
        assert_eq!(common::done(&server, 0).await?, None);
        let member = Member::join(&client, common::group("orders")).await?;
        assert_eq!(common::next(&member).await?.0, "a");
        member.leave().await;
        Ok(())
    });
}

// [PRG-131]
#[test]
fn a_program_that_stops_ends_what_is_in_work_and_begins_nothing() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["a", "b"])).await?;
        let member = Member::join(&client, common::group("orders")).await?;
        let (_, place) = common::next(&member).await?;
        member.finish();
        assert_eq!(member.count_in_work(), 1);
        let ended = time::timeout(Duration::from_millis(500), member.finished()).await;
        assert!(ended.is_err(), "the member left with a message in work");
        member.done(&place, 0);
        let more = time::timeout(Duration::from_millis(500), common::next(&member)).await;
        assert!(more.is_err(), "a message began after the request to stop");
        member.finished().await;
        assert_eq!(common::done(&server, 0).await?, Some(1));
        Ok(())
    });
}

// [PRG-130]
#[test]
fn a_member_that_the_servers_do_not_hear_says_so() {
    common::run(async {
        let server = common::server(1)?;
        let client = common::client(&server).await?;
        client.send(common::messages(&["a"])).await?;
        let member = Member::join(&client, common::group("orders")).await?;
        assert_eq!(member.problems(), Vec::<String>::new());
        let (_, place) = common::next(&member).await?;
        let refused = [RDKafkaRespErr::RD_KAFKA_RESP_ERR_REBALANCE_IN_PROGRESS; 5];
        server.request_errors(RDKafkaApiKey::OffsetCommit, &refused);
        member.done(&place, 0);
        // It tells them until they take it.
        common::told(&server, 0, 1).await?;
        let said = common::said(&client);
        assert!(
            said.iter()
                .any(|line| line
                    .contains("a group has no place in a topic group=billing topic=orders")),
            "{said:?}"
        );
        member.leave().await;
        Ok(())
    });
}
