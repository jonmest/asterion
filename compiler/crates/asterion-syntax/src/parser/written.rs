//! Code as it is written, for messages that show the same code in another form.

use asterion_span::TextRange;
use asterion_spec::SpecRule;

use super::{Parser, Spacing};
use crate::kind::TokenSet;
use crate::{Said, SyntaxError, SyntaxFix, SyntaxKind};

/// How long code can be that a message repeats.
pub(super) const MAX_SHOWN: usize = 80;

/// What an expression without operators and keywords consists of, outside of its brackets.
const SIMPLE: TokenSet = TokenSet::new(&[
    SyntaxKind::LowerIdent,
    SyntaxKind::UpperIdent,
    SyntaxKind::Integer,
    SyntaxKind::Float,
    SyntaxKind::Dot,
    SyntaxKind::SelfKw,
    SyntaxKind::TrueKw,
    SyntaxKind::FalseKw,
]);

/// What a name is called for a moment, until its value is in the variable that can change.
const FIRST_NAME: &str = "_value";

/// An expression with a condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Conditional {
    If,
    IfElse,
    While,
}

/// Which names in the pattern of a `let` can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Changing {
    /// Those with `mut` before them, as in `let (mut a, b)`.
    Marked,
    /// All of them, as in `let mut (a, b)`.
    All,
}

/// Tokens of the text: those from `start` until before `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part {
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl Part {
    /// The token at `position` alone.
    pub(crate) fn token(position: usize) -> Self {
        Self {
            start: position,
            end: position + 1,
        }
    }
}

impl Parser<'_> {
    /// What was read from the token `start` on.
    pub(crate) fn part_from(&self, start: usize) -> Part {
        Part {
            start,
            end: self.position,
        }
    }

    pub(super) fn range_of(&self, part: Part) -> TextRange {
        let first = self.input.range(part.start);
        if part.end <= part.start {
            return TextRange::empty(first.start());
        }
        first.cover(self.input.range(part.end - 1))
    }

    /// The code of a part, if it is short enough for a message and on one line.
    pub(crate) fn shown(&self, part: Part) -> Option<&str> {
        let text = self.input.slice(self.range_of(part));
        let is_short = text.len() <= MAX_SHOWN && !text.contains('\n');
        (is_short && !text.is_empty()).then_some(text)
    }

    /// Whether a part needs no parentheses before `.` or after `!`. The part is short.
    pub(super) fn is_simple(&self, part: Part) -> bool {
        let mut depth = 0_usize;
        (part.start..part.end).all(|position| {
            let kind = self.input.get(position).kind;
            if matches!(kind, SyntaxKind::RParen | SyntaxKind::RBracket) {
                depth = depth.saturating_sub(1);
                return true;
            }
            let is_inside = depth > 0;
            if matches!(kind, SyntaxKind::LParen | SyntaxKind::LBracket) {
                depth += 1;
                return true;
            }
            is_inside || SIMPLE.contains(kind)
        })
    }

    /// The part inside of the parentheses, if one pair is around all of it.
    pub(super) fn without_parentheses(&self, part: Part) -> Part {
        let mut depth = 0_usize;
        for position in part.start..part.end {
            let kind = self.input.get(position).kind;
            if kind == SyntaxKind::LParen {
                depth += 1;
            } else if kind == SyntaxKind::RParen {
                depth = depth.saturating_sub(1);
            }
            let is_tuple = depth == 1 && kind == SyntaxKind::Comma;
            if is_tuple || depth == 0 && position + 1 < part.end {
                return part;
            }
        }
        let is_pair = depth == 0 && self.input.get(part.start).kind == SyntaxKind::LParen;
        if !is_pair || part.end < part.start + 3 {
            return part;
        }
        Part {
            start: part.start + 1,
            end: part.end - 1,
        }
    }

    /// Whether the token `ahead` places ahead follows the one before it without a space.
    pub(super) fn is_joined(&self, ahead: usize) -> bool {
        self.spacing(ahead) == Spacing::Joined
    }

    /// Reports a mistake that was found after its code had been read.
    pub(super) fn error_about(
        &mut self,
        rule: SpecRule,
        part: Part,
        message: String,
        fix: Option<SyntaxFix>,
    ) {
        let mut error = SyntaxError::new(rule, self.range_of(part), message);
        error.fix = fix;
        self.errors.push(error);
    }

    /// Reports the operator that was read after `pipeline`, if there was one.
    pub(crate) fn report_operator_after_stages(&mut self, pipeline: Part) {
        let rest = self.part_from(pipeline.end);
        if rest.start == rest.end {
            return;
        }
        let operator = self.input.text(rest.start);
        let has_stage = (rest.start..rest.end)
            .any(|position| self.input.get(position).kind == SyntaxKind::PipeGt);
        let shown = self.shown(pipeline).zip(self.shown(rest));
        let (shown, fix) = match shown.filter(|_| !has_stage) {
            Some((pipeline_text, rest)) => {
                let with_parentheses = format!("({pipeline_text})");
                let fix = SyntaxFix::to(&with_parentheses, self.range_of(pipeline));
                (format!("{with_parentheses} {rest}"), Some(fix))
            }
            None => (format!("(items |> sorted()) {operator} other"), None),
        };
        let message = format!("a pipeline before `{operator}` needs parentheses: write `{shown}`");
        self.error_about(SpecRule::GRM_11, pipeline, message, fix);
    }

    pub(crate) fn starts_with_let(&self, part: Part) -> bool {
        self.input.get(part.start).kind == SyntaxKind::LetKw
    }

    /// Whether a pattern can fit a `Bool`, as far as its form shows.
    pub(crate) fn fits_bool(&self, pattern: Part) -> bool {
        const PARTS: TokenSet = TokenSet::new(&[
            SyntaxKind::TrueKw,
            SyntaxKind::FalseKw,
            SyntaxKind::LowerIdent,
            SyntaxKind::Underscore,
            SyntaxKind::Pipe,
        ]);
        (pattern.start..pattern.end).all(|position| PARTS.contains(self.input.get(position).kind))
    }

    /// Reports that `&&` cannot join conditions of which one is a `let` (EXP-46).
    pub(crate) fn report_conditions(&mut self, kind: Conditional, conditions: &[Part]) {
        let [first, second, more @ ..] = conditions else {
            return;
        };
        let texts: Option<Vec<_>> = conditions.iter().map(|part| self.shown(*part)).collect();
        let is_guard =
            more.is_empty() && self.starts_with_let(*first) && !self.starts_with_let(*second);
        let advice = match (kind, texts.as_deref()) {
            (Conditional::IfElse, Some([_, guard])) if is_guard => self.as_match(*first, guard),
            (Conditional::If | Conditional::IfElse, Some(texts)) => Some(nested(texts)),
            (Conditional::While, Some(texts)) => Some(self.as_exits(texts, conditions)),
            (_, None) => None,
        };
        let (word, rule) = match kind {
            Conditional::If | Conditional::IfElse => ("if", SpecRule::EXP_46),
            Conditional::While => ("while", SpecRule::EXP_20),
        };
        let advice = advice.unwrap_or_else(|| match kind {
            Conditional::While => "while let Some(a) = b { if !c { break } ... }".to_owned(),
            Conditional::If | Conditional::IfElse => {
                "if let Some(a) = b { if c { ... } }".to_owned()
            }
        });
        let both = if kind == Conditional::IfElse && !advice.starts_with("match") {
            ", with the `else` after both blocks"
        } else {
            ""
        };
        let message =
            format!("`{word} let` has one condition, without `&&`: write `{advice}`{both}");
        self.error_about(rule, *second, message, None);
    }

    /// `match a { Some(n) if n > 2 => ..., _ => ... }` for `if let Some(n) = a && n > 2`.
    fn as_match(&self, condition: Part, guard: &str) -> Option<String> {
        let equals = (condition.start..condition.end)
            .find(|position| self.input.get(*position).kind == SyntaxKind::Eq)?;
        let pattern = Part {
            start: condition.start + 1,
            end: equals,
        };
        let value = Part {
            start: equals + 1,
            end: condition.end,
        };
        let (pattern, value) = (self.shown(pattern)?, self.shown(value)?);
        Some(format!(
            "match {value} {{ {pattern} if {guard} => ..., _ => ... }}"
        ))
    }

    /// `while let Some(n) = next() { if !(n > 2) { break } ... }`, where each condition after the
    /// first can end the loop.
    fn as_exits(&self, texts: &[&str], conditions: &[Part]) -> String {
        let parts = texts.iter().zip(conditions).enumerate();
        let parts = parts.map(|(index, (text, part))| {
            if index == 0 {
                format!("while {text} {{")
            } else if self.starts_with_let(*part) {
                format!("{text} else {{ break }};")
            } else if self.is_simple(*part) {
                format!("if !{text} {{ break }}")
            } else {
                format!("if !({text}) {{ break }}")
            }
        });
        let parts: Vec<_> = parts.collect();
        parts.join(" ") + " ... }"
    }

    /// Reports the first `mut` before a name in a pattern (EXP-05).
    pub(crate) fn report_mut_in_pattern(&mut self, pattern: Part) {
        let word = (pattern.start..pattern.end).find(|position| self.is_mut_name(*position));
        let Some(word) = word else { return };
        let name = self.input.text(word + 1);
        let message = format!(
            "a name in a pattern has no `mut`: write `{name}{FIRST_NAME}` here, and `let mut \
             {name} = {name}{FIRST_NAME}` in the code after it"
        );
        let part = Part {
            start: word,
            end: word + 2,
        };
        self.error_about(SpecRule::EXP_05, part, message, None);
    }

    /// Whether `mut` stands before a name here.
    pub(crate) fn at_mut_name(&self) -> bool {
        self.is_mut_name(self.position)
    }

    fn is_mut_name(&self, position: usize) -> bool {
        self.input.get(position).kind == SyntaxKind::MutKw
            && self.input.get(position + 1).kind == SyntaxKind::LowerIdent
    }

    /// Reports `mut` in the pattern of the `let` that was read from `start` on, and shows the lines
    /// to write.
    pub(crate) fn report_mut_in_let(&mut self, start: usize, pattern: Part, changing: Changing) {
        let is_marked = (pattern.start..pattern.end).any(|position| self.is_mut_name(position));
        if changing == Changing::Marked && !is_marked {
            return;
        }
        let Some((first, names)) = self.with_first_names(pattern, changing) else {
            let message = "`let mut` takes a single name: give the parts names with `let`, and \
                           after it write `let mut name = part` for each that changes";
            return self.error_about(SpecRule::EXP_05, pattern, message.to_owned(), None);
        };
        let lines = names
            .iter()
            .map(|name| format!("let mut {name} = {name}{FIRST_NAME}"));
        let lines: Vec<_> = lines.collect();
        let message = format!(
            "`let mut` takes a single name: write `let {first} = ...`, and after it `{}`",
            lines.join("` and `")
        );
        let whole = self.part_from(start);
        let range = self.range_of(whole);
        let line_start = format!("\n{}", self.input.indentation(range.start()));
        let rest = TextRange::new(self.range_of(pattern).end(), range.end());
        let rest = self.input.slice(rest);
        let fix = SyntaxFix {
            message: "give the parts other names first".to_owned(),
            range,
            text: format!(
                "let {first}{rest}{line_start}{}",
                lines.join(line_start.as_str())
            ),
            said: Said::InMessage,
        };
        let is_complete = whole.end > pattern.end;
        self.error_about(
            SpecRule::EXP_05,
            pattern,
            message,
            is_complete.then_some(fix),
        );
    }

    /// The code of a short pattern in which each name that changes has another one, and these names.
    fn with_first_names(&self, pattern: Part, changing: Changing) -> Option<(String, Vec<&str>)> {
        self.shown(pattern)?;
        let mut text = String::new();
        let mut names = Vec::new();
        let mut before = self.range_of(pattern).start();
        for position in pattern.start..pattern.end {
            let range = self.input.range(position);
            text += self.input.slice(TextRange::new(before, range.start()));
            before = range.end();
            if self.is_mut_name(position) {
                before = self.input.range(position + 1).start();
                continue;
            }
            let name = self.input.text(position);
            if !self.is_changing(pattern, position, changing) {
                text += name;
                continue;
            }
            if self.is_field_name(pattern, position) {
                text += name;
                text += ": ";
            }
            text += name;
            text += FIRST_NAME;
            names.push(name);
        }
        (!names.is_empty()).then_some((text, names))
    }

    /// Whether the token at `position` of a pattern is a variable that changes.
    fn is_changing(&self, pattern: Part, position: usize, changing: Changing) -> bool {
        if self.input.get(position).kind != SyntaxKind::LowerIdent {
            return false;
        }
        let next = self.input.get(position + 1).kind;
        let is_marked = position > pattern.start && self.is_mut_name(position - 1);
        let is_label = matches!(next, SyntaxKind::Colon | SyntaxKind::Dot);
        is_marked || changing == Changing::All && !is_label
    }

    /// Whether the variable at `position` stands for a field with its name, as in `{ x, y }`.
    fn is_field_name(&self, pattern: Part, position: usize) -> bool {
        let mut depth = 0_usize;
        let mut last = None;
        for position in (pattern.start..position).rev() {
            let kind = self.input.get(position).kind;
            if matches!(
                kind,
                SyntaxKind::RBrace | SyntaxKind::RParen | SyntaxKind::RBracket
            ) {
                depth += 1;
            } else if matches!(
                kind,
                SyntaxKind::LBrace | SyntaxKind::LParen | SyntaxKind::LBracket
            ) {
                if depth == 0 {
                    return kind == SyntaxKind::LBrace && last != Some(SyntaxKind::Colon);
                }
                depth -= 1;
            }
            if kind != SyntaxKind::MutKw {
                last = last.or(Some(kind));
            }
        }
        false
    }
}

/// `if a { if b { ... } }` for `if a && b`.
fn nested(conditions: &[&str]) -> String {
    let opened = conditions.join(" { if ");
    format!("if {opened} {{ ...{}", " }".repeat(conditions.len()))
}
