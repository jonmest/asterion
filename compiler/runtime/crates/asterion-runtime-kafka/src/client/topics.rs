//! What a client asks the servers about topics: whether they are there, where their partitions end, and
//! whether their replicas are in step.

use std::sync::Arc;
use std::time::Duration;

use rdkafka::error::RDKafkaErrorCode;
use rdkafka::producer::Producer as _;
use rdkafka::topic_partition_list::{Offset, TopicPartitionList};

use crate::blocking;
use crate::client::Sender;
use crate::member::{Done, Partition};
use crate::native;
use crate::problems::{Problem, codes};

/// A topic to ask for when only the answer matters: Kafka keeps in it what groups are done with.
/// Asking for no topic in particular would give all of them.
pub(crate) const ANY: &str = "__consumer_offsets";

/// The number of bytes that the name of a topic can have in Kafka.
const LONGEST_NAME: usize = 249;

/// How long to ask why a message was late, which is late already.
const WHY: Duration = Duration::from_secs(1);

/// All partitions of a topic, if it is there and the program may use it.
pub(crate) fn partitions(
    sender: &Sender,
    topic: &str,
    limit: Duration,
) -> Result<Vec<Partition>, Problem> {
    // `rdkafka` panics for a longer name than `librdkafka` takes.
    let Some(asker) = sender.get().filter(|_| topic.len() <= LONGEST_NAME) else {
        return Err(Problem::NoTopic(topic.to_owned()));
    };
    let found = asker.client().fetch_metadata(Some(topic), limit);
    let found = found.map_err(|error| Problem::about(topic, &error))?;
    // The answer is about the one topic that was asked for.
    let Some(found) = found.topics().first() else {
        return Err(Problem::NoTopic(topic.to_owned()));
    };
    if let Some(code) = found.error().map(RDKafkaErrorCode::from)
        && codes::is_lasting(code)
    {
        return Err(Problem::of_code(topic, code));
    }
    let topic: Arc<str> = topic.into();
    let numbered = found.partitions().iter().map(|partition| Partition {
        topic: Arc::clone(&topic),
        number: partition.id(),
    });
    Ok(numbered.collect())
}

/// Which place of a partition to look for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    /// The first message that is still kept.
    First,
    /// The one of the message that comes next, also if a transaction is still open before it.
    End,
    /// The first message with this time or a later one, in milliseconds, and otherwise the end.
    Since(i64),
}

/// The places in these partitions, if the servers answer for all of them.
pub(crate) fn places(
    sender: &Sender,
    all: &[Partition],
    wanted: Wanted,
    limit: Duration,
) -> Option<Vec<Done>> {
    let mut asked = native::list(all);
    // In the place of a time, the first and the last place have numbers of their own.
    let time = match wanted {
        Wanted::First => Offset::Beginning,
        Wanted::End => Offset::End,
        Wanted::Since(time) => Offset::Offset(time.max(0)),
    };
    asked.set_all_offsets(time).ok()?;
    let found: TopicPartitionList = native::places(sender.get()?.client(), asked, limit)?;
    let mut places = native::done(&found);
    let is_open = |place: &Done| place.next < 0;
    if places.iter().any(is_open) {
        // There is no message as late as that.
        if !matches!(wanted, Wanted::Since(_)) {
            return None;
        }
        let ends = self::places(sender, all, Wanted::End, limit)?;
        let open = places.iter_mut().filter(|place| is_open(place));
        for place in open {
            let end = ends.iter().find(|end| end.partition == place.partition)?;
            place.next = end.next;
        }
    }
    Some(places)
}

/// Why the servers did not keep a message for a topic in time, if none of them was away.
pub(crate) async fn why_late(sender: &Sender, topic: &str) -> String {
    let (sender, asked) = (Arc::clone(sender), topic.to_owned());
    let found = blocking::run(move || Ok(replicas(&sender, &asked)));
    let unknown = || format!("no server answered for the topic `{topic}`");
    found.await.ok().flatten().unwrap_or_else(unknown)
}

/// What the replicas of a topic say about messages that were not kept.
fn replicas(sender: &Sender, topic: &str) -> Option<String> {
    let found = sender
        .get()?
        .client()
        .fetch_metadata(Some(topic), WHY)
        .ok()?;
    let partitions = found.topics().first()?.partitions();
    if let Some(partition) = partitions.iter().find(|one| one.leader() < 0) {
        let number = partition.id();
        return Some(format!(
            "no server leads the partition `{topic}/{number}` now"
        ));
    }
    let in_step = partitions.iter().map(|one| one.isr().len()).min()?;
    let all = partitions.iter().map(|one| one.replicas().len()).max()?;
    Some(if in_step < all {
        format!(
            "{in_step} of {all} replicas of the topic `{topic}` are in step, which can be fewer \
             than the topic needs for a message (`min.insync.replicas`)"
        )
    } else {
        format!(
            "the servers of the topic `{topic}` answer now, but the time for the message was over"
        )
    })
}
