//! Messages that the servers deleted before somebody read them.

use asterion_runtime_io::notices::Notice;

/// What `librdkafka` calls the lines in its log about places that are not there any more.
pub(crate) const PLACE: &str = "OFFSET";

/// What a notice about deleted messages of a topic is about.
pub(crate) fn deleted(topic: &str) -> String {
    format!("deleted {topic}")
}

/// Messages that were deleted before the member read them.
pub(crate) struct Gone<'line> {
    topic: &'line str,
    /// The number of the partition, and that of the first message that is gone.
    partition: &'line str,
    from: i64,
    /// How many there are, if it is known.
    count: Option<i64>,
}

impl Gone<'_> {
    /// Reads a line such as `orders [3]: offset reset (at offset 5 (leader epoch 0), broker 1) to
    /// cached BEGINNING offset 9 (leader epoch -1): fetch failed due to requested offset not available`.
    pub(crate) fn read(line: &str) -> Option<Gone<'_>> {
        let line = match line.strip_prefix("[thrd:") {
            Some(rest) => rest.split_once("]: ")?.1,
            None => line,
        };
        let (partition, rest) = line.split_once(": offset reset (at ")?;
        let (topic, partition) = partition.split_once(" [")?;
        let partition = partition.trim_end_matches(']');
        let number = |text: &str| {
            let digits = text.split(|sign: char| !sign.is_ascii_digit()).next()?;
            digits.parse::<i64>().ok()
        };
        let from = rest.strip_prefix("offset ").and_then(number)?;
        let to = rest
            .split_once("BEGINNING offset ")
            .and_then(|(_, rest)| number(rest));
        Some(Gone {
            topic,
            partition,
            from,
            count: to.filter(|to| *to >= from).map(|to| to - from),
        })
    }

    /// What to say about it.
    pub(crate) fn notice(&self) -> Notice {
        let place = format!("{}/{}/{}", self.topic, self.partition, self.from);
        let about = deleted(self.topic);
        match self.count {
            Some(count) => {
                let message = "kafka: messages were deleted before this program read them";
                Notice::warning(&about, message)
                    .with("topic", self.topic)
                    .with("message", place)
                    .with("messages", count)
                    .with("reason", "the topic keeps them for too short a time")
            }
            None => Notice::warning(&about, "kafka: the next message is not there any more")
                .with("topic", self.topic)
                .with("message", place)
                .with(
                    "next",
                    "the program goes on with the first one that is there",
                ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Gone;

    // [PRG-130]
    #[test]
    fn a_line_says_how_many_messages_are_gone() {
        let read = |line| Gone::read(line).map(|gone| gone.notice().to_string());
        let line = "[thrd:main]: orders [3]: offset reset (at offset 5 (leader epoch 0), broker 1) to \
                    cached BEGINNING offset 9 (leader epoch -1): fetch failed: Broker: Offset out of \
                    range";
        let text = read(line).unwrap_or_default();
        assert!(
            text.contains("were deleted") && text.contains("message=orders/3/5 messages=4"),
            "{text}"
        );
        let line = "orders [3]: offset reset (at offset 5, broker 1) to BEGINNING: fetch failed";
        let text = read(line).unwrap_or_default();
        assert!(
            text.contains("is not there any more") && text.contains("message=orders/3/5"),
            "{text}"
        );
        assert_eq!(read("something else"), None);
    }
}
