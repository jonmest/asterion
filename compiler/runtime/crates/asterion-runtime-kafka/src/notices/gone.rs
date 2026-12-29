//! Messages that the servers deleted before somebody read them.

use super::words;

/// What `librdkafka` calls the lines in its log about places that are not there any more.
pub(crate) const PLACE: &str = "OFFSET";

/// What a notice about deleted messages of a topic is about.
pub(crate) fn deleted(topic: &str) -> String {
    format!("deleted {topic}")
}

/// Messages that were deleted before the member read them.
pub(crate) struct Gone<'line> {
    pub(crate) topic: &'line str,
    pub(crate) text: String,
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
        let text = match to {
            Some(to) if to >= from => format!(
                "{} from {topic}/{partition}/{from} on were deleted before this program read them: \
                 the topic keeps them for too short a time",
                words::messages(to - from)
            ),
            _ => format!(
                "there is no message {topic}/{partition}/{from}, where the group or the program was, so it goes on \
                 with the first one that is there"
            ),
        };
        Some(Gone { topic, text })
    }
}

#[cfg(test)]
mod tests {
    use super::Gone;

    // [PRG-130]
    #[test]
    fn a_line_says_how_many_messages_are_gone() {
        let read = |line| Gone::read(line).map(|gone| gone.text);
        let line = "[thrd:main]: orders [3]: offset reset (at offset 5 (leader epoch 0), broker 1) to \
                    cached BEGINNING offset 9 (leader epoch -1): fetch failed: Broker: Offset out of \
                    range";
        let text = read(line).unwrap_or_default();
        assert!(
            text.starts_with("4 messages from orders/3/5 on were deleted"),
            "{text}"
        );
        let line = "orders [3]: offset reset (at offset 5, broker 1) to BEGINNING: fetch failed";
        let text = read(line).unwrap_or_default();
        assert!(text.starts_with("there is no message orders/3/5"), "{text}");
        assert_eq!(read("something else"), None);
    }
}
