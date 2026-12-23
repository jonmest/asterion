//! The tags whose text the compiler checks where it is written: `regex"..."` (PRG-51),
//! `date"..."` (PRG-58), `duration"..."` (PRG-14), and `decimal"..."` (TYP-55).

use asterion_diag::Report;
use asterion_resolve::{Argument, Expr, ExprId, Literal};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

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
    module: &'static str,
    tag: &'static str,
    rule: SpecRule,
    /// What it is called in messages.
    kind: &'static str,
    is_right: fn(&str) -> bool,
    /// What the text is, with an example.
    what: &'static str,
    /// What to write if there are values in the text.
    instead: &'static str,
}

const WRITTEN: [Written; 3] = [
    Written {
        module: "std/date",
        tag: "date",
        rule: SpecRule::PRG_58,
        kind: "date",
        is_right: is_date,
        what: "a date such as `2026-12-22`",
        instead: "Date.of(year, month, day)",
    },
    Written {
        module: "std/duration",
        tag: "duration",
        rule: SpecRule::PRG_14,
        kind: "length of time",
        is_right: is_duration,
        what: "a length of time such as `1h 30m`, `1.5s`, or `250ms`",
        instead: "Duration.seconds(count)",
    },
    Written {
        module: "std/decimal",
        tag: "decimal",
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
        if self.is_library_function(item, "std/regex", "regex") {
            // A pattern with values is checked when it is made.
            let pattern = text?;
            let problem = regex_syntax::parse(pattern).err()?;
            let message = format!("`{pattern}` is not a valid regular expression: {problem}");
            let rule = SpecRule::PRG_51;
            return Some(TagProblem { rule, message });
        }
        let mut tags = WRITTEN.iter();
        let written = tags.find(|tag| self.is_library_function(item, tag.module, tag.tag))?;
        let message = match text {
            Some(text) if (written.is_right)(text) => return None,
            Some(text) => format!("`{text}` is not {}", written.what),
            None => format!(
                "`{}` takes no values, because the compiler checks the {}: write `{}`",
                written.tag, written.kind, written.instead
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
                tag.kind, tag.tag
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
        let tag = tags.find(|tag| self.is_library_function(item, tag.module, "parse"))?;
        (tag.is_right)(&text).then_some((tag, text))
    }

    fn is_library_function(&self, item: ItemId, module: &str, name: &str) -> bool {
        self.context.is_library_function(item, module, name)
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

/// Whether a text is what `Duration.parse` reads, such as `1h 30m`: the units from the largest to the
/// smallest, each at most once, with a space between them or not. Only seconds can have a fraction.
fn is_duration(text: &str) -> bool {
    let units = [
        ("d", 86_400_000),
        ("h", 3_600_000),
        ("m", 60_000),
        ("s", 1000),
        ("ms", 1),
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
        let millis = millis_of_unit(number, size);
        total = total.and_then(|total| total.checked_add(millis?));
        let next = after.strip_prefix(' ').filter(|next| !next.is_empty());
        rest = next.unwrap_or(after);
    }
    !text.is_empty() && rest.is_empty() && total.is_some()
}

fn millis_of_unit(number: &str, size: i64) -> Option<i64> {
    let (whole, part) = match number.split_once('.') {
        Some((whole, part)) if size == 1000 && (1..=3).contains(&part.len()) => (whole, part),
        Some(_) => return None,
        None => (number, ""),
    };
    let whole: i64 = whole.parse().ok()?;
    let part: i64 = format!("{part:0<3}").parse().ok()?;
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
    use super::{is_date, is_duration, is_exact_number};

    // [PRG-14]
    #[test]
    fn lengths_of_time_have_units_from_large_to_small() {
        for text in [
            "5s", "1h30m", "2d 4h", "1.5s", "250ms", "1m 5ms", "0s", "90m", "0.5s",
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
            "1.2345s",
            "1.s",
            "-5s",
            "5s ",
            " 5s",
            "1h  5m",
            "99999999999999999999s",
            "9223372036854775807s",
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
