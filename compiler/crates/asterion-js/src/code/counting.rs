//! Counting loops for a `for` over a range of whole numbers (EXP-19).
//!
//! The prelude implementation of `Iter` for `Range` is simple enough to write directly: a range
//! keeps its next number and whether there is one. The ends are read once before the first round.
//! The next number is moved on before the body, so `continue` works, and a range with the upper
//! end stops at `to` without adding one to it.

use std::fmt::Write as _;

use asterion_core::{Integer, Literal, PatternId};

use crate::code::iterations::{ForLoop, Kind};
use crate::code::statements::{self, Code, Target};
use crate::values;

/// The names of a counting loop over a range.
struct RangeNames {
    number: String,
    to: String,
    has_end: String,
    more: String,
    one: String,
}

impl Code<'_> {
    /// The code of a recognized `for` loop: its items are evaluated once, and then the loop runs.
    pub(crate) fn emit_known_loop(&self, found: &ForLoop, depth: usize) -> String {
        let mut text = self.step(found.kept, depth);
        let Kind::Range(integer) = found.kind;
        let loop_code = self.counting_range(found, integer, depth);
        text.push_str(&loop_code);
        text
    }

    /// A loop over a range of whole numbers.
    fn counting_range(&self, found: &ForLoop, integer: Integer, depth: usize) -> String {
        let space = statements::indent(depth);
        let items = self.variable(found.items);
        let id = found.id.0;
        let from = format!("$$from{id}");
        let to = format!("$$to{id}");
        let has_end = format!("$$hasEnd{id}");
        let names = RangeNames {
            number: format!("$$number{id}"),
            to: to.clone(),
            has_end: has_end.clone(),
            more: format!("$$more{id}"),
            one: values::literal(&Literal::Integer(1, integer)),
        };
        let mut text = format!(
            "{space}const {from} = {items}.from;\n\
             {space}const {to} = {items}.to;\n\
             {space}const {has_end} = {items}.has_end;\n\
             {space}let {number} = {from};\n\
             {space}let {more} = {has_end} ? {from} <= {to} : {from} < {to};\n",
            number = names.number,
            more = names.more,
        );
        let condition = names.more.clone();
        let write = || self.range_round(found, &names, depth + 1);
        text.push_str(&self.counted_loop(found.id, &condition, depth, write));
        text
    }

    /// One round of a range: gives the number to the pattern, moves on, and runs the body.
    fn range_round(&self, found: &ForLoop, names: &RangeNames, depth: usize) -> String {
        let space = statements::indent(depth);
        let inside = statements::indent(depth + 1);
        let (number, to) = (&names.number, &names.to);
        let (has_end, more, one) = (&names.has_end, &names.more, &names.one);
        let mut text = self.bind_item(found.item, number, depth);
        write!(
            text,
            "{space}if ({number} === {to}) {{\n\
             {inside}{more} = false;\n\
             {space}}} else {{\n\
             {inside}{number} = {number} + {one};\n\
             {inside}{more} = {has_end} ? {number} <= {to} : {number} < {to};\n\
             {space}}}\n"
        )
        .ok();
        text.push_str(&self.statements(found.round, Target::Ignored, depth));
        text
    }

    /// Gives the value of the round to the pattern of the loop.
    fn bind_item(&self, pattern: PatternId, value: &str, depth: usize) -> String {
        let meaning = self.meaning(pattern, value);
        let space = statements::indent(depth);
        let mut text = String::new();
        for variable in &meaning.variables {
            writeln!(text, "{space}const {} = {};", variable.name, variable.value).ok();
        }
        text
    }
}
