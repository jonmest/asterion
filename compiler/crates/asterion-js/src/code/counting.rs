//! Counting loops for a `for` over a range, an array, or a list (EXP-19).
//!
//! The prelude implementations of `Iter` for `Range`, `Array`, and `List` are simple enough to
//! write directly: a range keeps its next number and whether there is one, an array keeps a
//! position and reads its elements, and a list follows its links. The ends, length, or list are
//! read once before the first round. The next number or position is moved on before the body, so
//! `continue` works, and a range with the upper end stops at `to` without adding one to it.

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

/// The names of a loop over an array.
struct ArrayNames {
    items: String,
    position: String,
    length: String,
    item: String,
}

/// The names of a loop over a list.
struct ListNames {
    rest: String,
    item: String,
}

impl Code<'_> {
    /// The code of a recognized `for` loop: its items are evaluated once, and then the loop runs.
    pub(crate) fn emit_known_loop(&self, found: &ForLoop, depth: usize) -> String {
        let mut text = self.step(found.kept, depth);
        let loop_code = match found.kind {
            Kind::Range(integer) => self.counting_range(found, integer, depth),
            Kind::Array => self.counting_array(found, depth),
            Kind::List => self.counting_list(found, depth),
        };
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

    /// A loop over an array, with a position that counts up.
    fn counting_array(&self, found: &ForLoop, depth: usize) -> String {
        let space = statements::indent(depth);
        let id = found.id.0;
        let names = ArrayNames {
            items: self.variable(found.items).to_owned(),
            position: format!("$$position{id}"),
            length: format!("$$length{id}"),
            item: format!("$$item{id}"),
        };
        let mut text = format!(
            "{space}const {length} = {items}.length;\n\
             {space}let {position} = 0;\n",
            length = names.length,
            items = names.items,
            position = names.position,
        );
        let condition = format!("{} < {}", names.position, names.length);
        let write = || self.array_round(found, &names, depth + 1);
        text.push_str(&self.counted_loop(found.id, &condition, depth, write));
        text
    }

    /// One round of an array: reads the element, moves on, and runs the body.
    fn array_round(&self, found: &ForLoop, names: &ArrayNames, depth: usize) -> String {
        let space = statements::indent(depth);
        let (item, items, position) = (&names.item, &names.items, &names.position);
        let mut text = format!(
            "{space}const {item} = {items}[{position}];\n\
             {space}{position} = {position} + 1;\n"
        );
        text.push_str(&self.bind_item(found.item, item, depth));
        text.push_str(&self.statements(found.round, Target::Ignored, depth));
        text
    }

    /// A loop over a list, following its links.
    fn counting_list(&self, found: &ForLoop, depth: usize) -> String {
        let space = statements::indent(depth);
        let items = self.variable(found.items);
        let id = found.id.0;
        let names = ListNames {
            rest: format!("$$rest{id}"),
            item: format!("$$item{id}"),
        };
        let mut text = format!("{space}let {rest} = {items};\n", rest = names.rest,);
        let condition = format!("{}.tag === \"Link\"", names.rest);
        let write = || self.list_round(found, &names, depth + 1);
        text.push_str(&self.counted_loop(found.id, &condition, depth, write));
        text
    }

    /// One round of a list: reads the first element, moves on, and runs the body.
    fn list_round(&self, found: &ForLoop, names: &ListNames, depth: usize) -> String {
        let space = statements::indent(depth);
        let (rest, item) = (&names.rest, &names.item);
        let mut text = format!(
            "{space}const {item} = {rest}._0;\n\
             {space}{rest} = {rest}._1;\n"
        );
        text.push_str(&self.bind_item(found.item, item, depth));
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
