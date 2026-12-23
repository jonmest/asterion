//! The tags whose text the compiler checks where it is written: `regex"..."` (PRG-51),
//! `time"..."` (PRG-14), `date"..."` (PRG-58), `duration"..."` (PRG-136), and `decimal"..."` (TYP-55).

use asterion_diag::Report;
use asterion_resolve::{Argument, Expr, ExprId, Literal};
use asterion_span::ItemId;
use asterion_span::NodeId;
use asterion_spec::SpecRule;
use asterion_spec::library::{Known, names};

use crate::checker::Checker;
use crate::code::calls::Callable;

/// What is wrong with the text of a tag.
pub(crate) struct TagProblem {
    pub(crate) rule: SpecRule,
    pub(crate) message: String,
}

/// A tag for a value that is written in the program, which the function `parse` of the same module
/// reads from outside.
struct Written {
    tag: Known,
    rule: SpecRule,
    /// What it is called in messages.
    kind: &'static str,
    is_right: fn(&str) -> bool,
    /// What the text is, with an example.
    what: &'static str,
    /// What to write if there are values in the text.
    instead: &'static str,
}

const WRITTEN: [Written; 4] = [
    Written {
        tag: names::TIME_TAG,
        rule: SpecRule::PRG_14,
        kind: "time",
        is_right: is_time,
        what: "a time such as `2027-01-31T08:30:00Z`",
        instead: "Time.parse(text)",
    },
    Written {
        tag: names::DATE_TAG,
        rule: SpecRule::PRG_58,
        kind: "date",
        is_right: is_date,
        what: "a date such as `2026-12-22`",
        instead: "Date.new(year, month, day)",
    },
    Written {
        tag: names::DURATION_TAG,
        rule: SpecRule::PRG_136,
        kind: "length of time",
        is_right: is_duration,
        what: "a length of time such as `1h 30m`, `1.5s`, or `250ms`",
        instead: "Duration.seconds(count)",
    },
    Written {
        tag: names::DECIMAL_TAG,
        rule: SpecRule::TYP_55,
        kind: "number",
        is_right: is_exact_number,
        what: "a number such as `2.35` or `-12`",
        instead: "Decimal.parse(text)",
    },
];

impl Checker<'_, '_> {
    /// The mistake in the text of a tag that the compiler checks, if there is one.
    pub(super) fn tag_problem(
        &self,
        callable: &Callable,
        arguments: &[Argument],
    ) -> Option<TagProblem> {
        let text = self.whole_text(arguments);
        self.problem_of_tagged(callable.item?, text.as_deref())
    }

    /// The mistake in the text after the tag `item`, which is `None` if there are values in it.
    pub(crate) fn problem_of_tagged(&self, item: ItemId, text: Option<&str>) -> Option<TagProblem> {
        if self.context.is(item, names::REGEX_TAG) {
            // A pattern with values is checked when it is made.
            let pattern = text?;
            let problem = regex_syntax::parse(pattern).err()?;
            let message = format!("`{pattern}` is not a valid regular expression: {problem}");
            let rule = SpecRule::PRG_51;
            return Some(TagProblem { rule, message });
        }
        let mut tags = WRITTEN.iter();
        let written = tags.find(|tag| self.context.is(item, tag.tag))?;
        let message = match text {
            Some(text) if (written.is_right)(text) => return None,
            Some(text) => format!("`{text}` is not {}", written.what),
            None => format!(
                "`{}` takes no values, because the compiler checks the {}: write `{}`",
                written.tag.name, written.kind, written.instead
            ),
        };
        let rule = written.rule;
        Some(TagProblem { rule, message })
    }

    /// Says in the report of a failure what to write if the call at `node` reads a value that is
    /// written there: a tag does that without a failure.
    pub(crate) fn with_tag_advice(&self, report: Report, node: NodeId) -> Report {
        match self.read_at(node) {
            Some((tag, text)) => report.note(format!(
                "a {} that is written in the program cannot fail as `{}\"{text}\"`",
                tag.kind, tag.tag.name
            )),
            None => report,
        }
    }

    /// The text that the call at `node` reads, and the tag for it, if the text is written there.
    fn read_at(&self, node: NodeId) -> Option<(&'static Written, String)> {
        let mut expressions = self.body.expressions.iter();
        let (function, arguments) = expressions.find_map(|(_, found)| {
            if let Expr::Call {
                function,
                arguments,
            } = &found.content
                && found.node == node
            {
                return Some((*function, arguments));
            }
            None
        })?;
        let mut functions = self.found.functions.iter();
        let item = functions.find(|at| at.id == function)?.used.item;
        let [argument] = &arguments[..] else {
            return None;
        };
        let text = self.written_text(argument.value)?;
        let mut tags = WRITTEN.iter();
        let tag = tags.find(|tag| self.reads_for(item, tag))?;
        (tag.is_right)(&text).then_some((tag, text))
    }

    /// Whether `item` is the function `parse` next to the tag, which reads the same text from outside.
    fn reads_for(&self, item: ItemId, tag: &Written) -> bool {
        let tag = self.context.item_of(tag.tag);
        tag.is_some_and(|tag| tag.file == item.file) && self.context.text(item.name) == "parse"
    }

    /// The text of a tag without values.
    fn whole_text(&self, arguments: &[Argument]) -> Option<String> {
        let [fragments, _] = arguments else {
            return None;
        };
        let Expr::List {
            elements,
            rest: None,
        } = &self.body.expressions[fragments.value].content
        else {
            return None;
        };
        let [text] = elements[..] else {
            return None;
        };
        self.written_text(text)
    }

    /// The text of a string that is written without values in it.
    fn written_text(&self, id: ExprId) -> Option<String> {
        if let Expr::Literal(Literal::String(text)) = self.body.expressions[id].content {
            return Some(self.context.text(text));
        }
        None
    }
}

/// Whether a text is a day of the calendar such as `2026-12-22`, with a year of four digits.
fn is_date(text: &str) -> bool {
    let parts: Vec<_> = text.split('-').collect();
    let [year, month, day] = parts[..] else {
        return false;
    };
    let number = |part: &str, digits: usize| {
        let fits = part.len() == digits && part.bytes().all(|byte| byte.is_ascii_digit());
        fits.then(|| part.parse::<u32>().ok()).flatten()
    };
    let (Some(year), Some(month), Some(day)) = (number(year, 4), number(month, 2), number(day, 2))
    else {
        return false;
    };
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1..=days).contains(&day)
}

/// Whether a text is a moment such as `2027-01-31T09:30:00.25+01:00`: a day, a time of day with seconds,
/// and `Z` or how far the clocks are ahead of UTC.
fn is_time(text: &str) -> bool {
    let Some((day, rest)) = text.split_once('T') else {
        return false;
    };
    let Some(at) = rest.find(['Z', '+', '-']) else {
        return false;
    };
    let (clock, offset) = rest.split_at(at);
    let (seconds, part) = clock.split_once('.').unwrap_or((clock, "0"));
    let is_part = (1..=6).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit());
    let ahead = offset.strip_prefix(['+', '-']);
    is_date(day)
        && is_part
        && are_parts(seconds, &[24, 60, 60])
        && (offset == "Z" || ahead.is_some_and(|ahead| are_parts(ahead, &[24, 60])))
}

/// Whether a text is numbers of two digits with `:` between them, each smaller than its end.
fn are_parts(text: &str, ends: &[u32]) -> bool {
    let parts: Vec<_> = text.split(':').collect();
    let is_below = |part: &str, end: u32| {
        let is_number = part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit());
        is_number && part.parse::<u32>().is_ok_and(|number| number < end)
    };
    parts.len() == ends.len()
        && parts
            .iter()
            .zip(ends)
            .all(|(part, end)| is_below(part, *end))
}

/// Whether a text is what `Duration.parse` reads, such as `1h 30m`: the units from the largest to the
/// smallest, each at most once, with a space between them or not. Only seconds and milliseconds can
/// have a fraction. The form of ISO 8601 is for other programs, and not for a tag.
fn is_duration(text: &str) -> bool {
    let units = [
        ("d", 86_400_000_000),
        ("h", 3_600_000_000),
        ("m", 60_000_000),
        ("s", 1_000_000),
        ("ms", 1000),
        ("us", 1),
    ];
    let mut rest = text;
    let mut total = Some(0_i64);
    for (unit, size) in units {
        let end = rest.find(|one: char| !one.is_ascii_digit() && one != '.');
        let (number, after) = rest.split_at(end.unwrap_or(rest.len()));
        let is_other = unit == "m" && after.starts_with("ms");
        let Some(after) = after.strip_prefix(unit).filter(|_| !is_other) else {
            continue;
        };
        let micros = micros_of_unit(number, size);
        total = total.and_then(|total| total.checked_add(micros?));
        let next = after.strip_prefix(' ').filter(|next| !next.is_empty());
        rest = next.unwrap_or(after);
    }
    !text.is_empty() && rest.is_empty() && total.is_some()
}

fn micros_of_unit(number: &str, size: i64) -> Option<i64> {
    let places = match size {
        1_000_000 => 6,
        1000 => 3,
        _ => 0,
    };
    let (whole, part) = match number.split_once('.') {
        Some((whole, part)) if (1..=places).contains(&part.len()) => (whole, part),
        Some(_) => return None,
        None => (number, "0"),
    };
    let whole: i64 = whole.parse().ok().filter(|_| whole.len() <= 18)?;
    let part: i64 = format!("{part:0<places$}").parse().ok()?;
    whole.checked_mul(size)?.checked_add(part)
}

/// Whether a text is what `Decimal.parse` reads, such as `-2.35`.
fn is_exact_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, places) = digits.split_once('.').unwrap_or((digits, "0"));
    [whole, places]
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::{is_date, is_duration, is_exact_number, is_time};

    // [PRG-14]
    #[test]
    fn times_are_a_day_a_clock_and_an_offset() {
        for text in [
            "2027-01-31T08:30:00Z",
            "2027-01-31T08:30:00.25+01:00",
            "0000-01-01T23:59:59.999999-23:59",
        ] {
            assert!(is_time(text), "{text}");
        }
        let wrong = [
            "",
            "T",
            "2027-01-31",
            "2027-01-31T08:30:00",
            "2027-01-31T08:30Z",
            "2027-01-31 08:30:00Z",
            "2027-02-29T08:30:00Z",
            "2027-01-31T24:00:00Z",
            "2027-01-31T08:60:00Z",
            "2027-01-31T08:30:60Z",
            "2027-01-31T08:30:00.Z",
            "2027-01-31T08:30:00.1234567Z",
            "2027-01-31T08:30:00z",
            "2027-01-31T08:30:00Z ",
            "2027-01-31T08:30:00+0100",
            "2027-01-31T08:30:00+24:00",
            "2027-01-31T08:30:00++1:00",
        ];
        for text in wrong {
            assert!(!is_time(text), "{text}");
        }
    }

    // [PRG-136]
    #[test]
    fn lengths_of_time_have_units_from_large_to_small() {
        for text in [
            "5s",
            "1h30m",
            "2d 4h",
            "1.5s",
            "250ms",
            "1m 5ms",
            "0s",
            "90m",
            "0.5s",
            "1.123456s",
            "2.5ms",
            "7us",
            "1s 5us",
        ] {
            assert!(is_duration(text), "{text}");
        }
        let wrong = [
            "",
            " ",
            "5",
            "s",
            "5 s",
            "1m 1h",
            "1s 1s",
            "1.5h",
            "1.1234567s",
            "1.2345ms",
            "1.5us",
            "PT5S",
            "1.s",
            "-5s",
            "5s ",
            " 5s",
            "1h  5m",
            "99999999999999999999s",
            "9223372036855s",
            "1.2.3s",
            ".5s",
            "1h ",
            "1h.s",
        ];
        for text in wrong {
            assert!(!is_duration(text), "{text}");
        }
    }

    // [TYP-55]
    #[test]
    fn exact_numbers_are_digits_with_a_point_between_them() {
        for text in ["2.35", "-12", "0", "007.50", "-0.0"] {
            assert!(is_exact_number(text), "{text}");
        }
        for text in [
            "", "-", ".5", "5.", "1.2.3", "1,5", " 1", "1e5", "+1", "--1", "1_000",
        ] {
            assert!(!is_exact_number(text), "{text}");
        }
    }

    // [PRG-58]
    #[test]
    fn dates_are_days_of_the_calendar() {
        for text in ["2026-12-22", "2024-02-29", "2000-02-29", "0000-01-01"] {
            assert!(is_date(text), "{text}");
        }
        let wrong = [
            "",
            "2026-12",
            "2026-13-01",
            "2026-00-01",
            "2026-04-31",
            "2026-02-29",
            "1900-02-29",
            "2026-1-01",
            "2026-01-00",
            "+026-01-01",
            "2026-12-22T",
            "02026-12-22",
        ];
        for text in wrong {
            assert!(!is_date(text), "{text}");
        }
    }
}
