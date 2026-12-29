//! The operators for bits that other languages have. In Asterion they are functions (TYP-48), so each
//! is read as what it was meant for, and the message shows the call to write.

use std::ops::Range;

use asterion_spec::SpecRule;

use crate::parser::Parser;
use crate::parser::written::Part;
use crate::{SyntaxError, SyntaxFix, SyntaxKind};

/// An operator for bits.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BitOperator {
    symbol: &'static str,
    function: &'static str,
    /// How tight it binds among these operators, as in Rust and Python.
    pub(crate) strength: u8,
}

const OPERATORS: &[BitOperator] = &[
    BitOperator {
        symbol: "|",
        function: "bit_or",
        strength: 0,
    },
    BitOperator {
        symbol: "^",
        function: "bit_xor",
        strength: 1,
    },
    BitOperator {
        symbol: "&",
        function: "bit_and",
        strength: 2,
    },
    BitOperator {
        symbol: "<<",
        function: "shift_left",
        strength: 3,
    },
    BitOperator {
        symbol: ">>",
        function: "shift_right",
        strength: 3,
    },
    BitOperator {
        symbol: ">>>",
        function: "shift_right",
        strength: 3,
    },
];

/// An operator for bits in the code.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WrittenBits {
    pub(crate) operator: BitOperator,
    /// Its tokens.
    symbol: Part,
    /// Whether it changes a variable, as `&=` does.
    pub(crate) assigns: bool,
}

impl Parser<'_> {
    /// The operator for bits here, if a value is before it.
    pub(crate) fn bit_operator(&self) -> Option<WrittenBits> {
        let first = self.current();
        let can_start = matches!(
            first,
            SyntaxKind::Lt | SyntaxKind::Gt | SyntaxKind::Pipe | SyntaxKind::Unknown
        );
        if !can_start || self.at_new_statement() {
            return None;
        }
        let is_part = |kind| {
            let is_order = matches!(kind, SyntaxKind::Lt | SyntaxKind::Gt);
            is_order || matches!(kind, SyntaxKind::LtEq | SyntaxKind::GtEq | SyntaxKind::Eq)
        };
        let mut count = 1;
        while count < 4 && self.is_joined(count) && is_part(self.nth(count)) {
            count += 1;
        }
        let symbol = Part {
            start: self.position,
            end: self.position + count,
        };
        let text = self.input.slice(self.range_of(symbol));
        let (text, assigns) = match text.strip_suffix('=') {
            Some(text) => (text, true),
            None => (text, false),
        };
        let operator = OPERATORS.iter().find(|operator| operator.symbol == text)?;
        // In `1 => a | 2 => b`, it stands before another arm.
        if first == SyntaxKind::Pipe && self.at_arm(1) {
            return None;
        }
        Some(WrittenBits {
            operator: *operator,
            symbol,
            assigns,
        })
    }

    /// Reads the operator that [`Parser::bit_operator`] found.
    pub(crate) fn bump_bit_operator(&mut self, written: WrittenBits) {
        while self.position < written.symbol.end && !self.at_end() {
            self.bump();
        }
    }

    /// Reports an operator whose left side starts at `start`, and whose right side was just read.
    pub(crate) fn report_bit_operator(&mut self, written: WrittenBits, start: usize) {
        let WrittenBits {
            operator, symbol, ..
        } = written;
        let left = Part {
            start,
            end: symbol.start,
        };
        let right = self.without_parentheses(self.part_from(symbol.end));
        let (place, receiver) = (self.with_calls(left), self.receiver(left));
        let call = receiver.zip(self.with_calls(right)).map(|(left, right)| {
            let function = operator.function;
            format!("{left}.{function}({right})")
        });
        let call = if written.assigns {
            place
                .zip(call)
                .map(|(place, call)| format!("{place} = {call}"))
        } else {
            call
        };
        let general = format!("value.{}(other)", operator.function);
        let symbol = self.input.slice(self.range_of(symbol));
        self.report_bits(start, symbol, call, &general);
    }

    /// Whether `~` stands before a value.
    pub(crate) fn at_bit_not(&self) -> bool {
        self.at(SyntaxKind::Unknown) && self.current_text() == "~"
    }

    /// Reports a `~` at `start`, whose value was just read.
    pub(crate) fn report_bit_not(&mut self, start: usize) {
        let value = self.receiver(self.part_from(start + 1));
        let call = value.map(|value| format!("{value}.bit_not()"));
        self.report_bits(start, "~", call, "value.bit_not()");
    }

    /// Says to write `call` for all code from `start` on. Messages about operators inside of it are
    /// part of this one.
    fn report_bits(&mut self, start: usize, symbol: &str, call: Option<String>, general: &str) {
        let range = self.range_of(self.part_from(start));
        let is_inside = |error: &SyntaxError| {
            error.rule == SpecRule::TYP_48 && error.range.start() >= range.start()
        };
        let count = self.errors.len();
        let first = self.errors.iter().rev();
        let first = first.take_while(|error| error.range.start() >= range.start());
        let kept = count - first.count();
        let mut inside = self.errors.split_off(kept);
        let is_only = !inside.iter().any(is_inside);
        // Code without its `}` counts the messages before it, and some of them go now.
        let before_open_code = self.errors_before.saturating_sub(kept);
        let of_those = inside.iter().take(before_open_code);
        self.errors_before -= of_those.filter(|error| is_inside(error)).count();
        inside.retain(|error| !is_inside(error));
        self.errors.append(&mut inside);
        let shown = call.as_deref().unwrap_or(general);
        let message = if is_only {
            format!("there is no `{symbol}`; write `{shown}`")
        } else {
            format!("bits have functions and no operators; write `{shown}`")
        };
        let mut error = SyntaxError::new(SpecRule::TYP_48, range, message);
        error.fix = call.map(|call| SyntaxFix::to(&call, range));
        self.errors.push(error);
    }

    /// The code of `part` as what a function is called on.
    fn receiver(&self, part: Part) -> Option<String> {
        let inside = self.without_parentheses(part);
        for part in [inside, part] {
            if self.is_simple(part) || self.is_one_call(part) {
                return self.with_calls(part);
            }
        }
        Some(format!("({})", self.with_calls(inside)?))
    }

    /// Whether all of `part` is an operator that was reported, which is a call then.
    fn is_one_call(&self, part: Part) -> bool {
        let range = self.range_of(part);
        let last = self.errors.last();
        last.is_some_and(|error| error.rule == SpecRule::TYP_48 && error.range == range)
    }

    /// The code of a short part, with calls for the operators that were reported in it.
    fn with_calls(&self, part: Part) -> Option<String> {
        let range = self.range_of(part);
        let mut text = self.shown(part)?.to_owned();
        let errors = self.errors.iter().rev();
        let inside = errors.take_while(|error| error.range.start() >= range.start());
        for error in inside {
            if error.rule != SpecRule::TYP_48 || error.range.end() > range.end() {
                continue;
            }
            let fix = error.fix.as_ref()?;
            let place = fix.range - range.start();
            text.replace_range(Range::<usize>::from(place), &fix.text);
        }
        Some(text)
    }
}
