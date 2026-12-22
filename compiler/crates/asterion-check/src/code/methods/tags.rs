//! The tags whose text the compiler checks where it is written: `regex"..."` (PRG-51) and
//! `date"..."` (PRG-58).

use asterion_diag::Report;
use asterion_resolve::{Argument, Expr, ExprId, Literal};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::Callable;

/// What is wrong with the text of a tag.
pub(super) struct TagProblem {
    pub(super) rule: SpecRule,
    pub(super) message: String,
}

impl Checker<'_, '_> {
    /// The mistake in the text of a tag that the compiler checks, if there is one.
    pub(super) fn tag_problem(
        &self,
        callable: &Callable,
        arguments: &[Argument],
    ) -> Option<TagProblem> {
        let item = callable.item?;
        if self.is_library_function(item, "std/regex", "regex") {
            // A pattern with values is checked when it is made.
            let pattern = self.whole_text(arguments)?;
            let problem = regex_syntax::parse(&pattern).err()?;
            let message = format!("`{pattern}` is not a valid regular expression: {problem}");
            let rule = SpecRule::PRG_51;
            return Some(TagProblem { rule, message });
        }
        if self.is_library_function(item, "std/date", "date") {
            let message = match self.whole_text(arguments) {
                Some(text) if is_date(&text) => return None,
                Some(text) => format!("`{text}` is not a date such as `2026-12-22`"),
                None => "`date` takes no values, because the compiler checks the date: write \
                         `Date.of(year, month, day)`"
                    .to_owned(),
            };
            let rule = SpecRule::PRG_58;
            return Some(TagProblem { rule, message });
        }
        None
    }

    /// Says in the report of a failure what to write if the call at `node` reads a date that is
    /// written there: a tag does that without a failure.
    pub(crate) fn with_tag_advice(&self, report: Report, node: NodeId) -> Report {
        match self.written_date(node) {
            Some(date) => report.note(format!(
                "a date that is written in the program cannot fail as `date\"{date}\"`"
            )),
            None => report,
        }
    }

    /// The date that the call at `node` reads, if it is written there.
    fn written_date(&self, node: NodeId) -> Option<String> {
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
        let is_read = self.is_library_function(item, "std/date", "parse") && is_date(&text);
        is_read.then_some(text)
    }

    fn is_library_function(&self, item: ItemId, module: &str, name: &str) -> bool {
        self.context.program().modules.find(module) == Some(item.file)
            && self.context.text(item.name) == name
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

#[cfg(test)]
mod tests {
    use super::is_date;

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
