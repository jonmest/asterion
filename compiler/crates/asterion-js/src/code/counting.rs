//! Counting loops for a `for` over a range, an array, or a list (EXP-19).
//!
//! The prelude implementations of `Iter` for `Range`, `Array`, and `List` are simple enough to
//! write directly: a range keeps its next number and whether there is one, an array keeps a
//! position and reads its elements, and a list follows its links. The ends, length, or list are
//! read once before the first round. The next number or position is moved on before the body, so
//! `continue` works, and a range stops at its last number without going on from it.

use std::fmt::Write as _;

use asterion_core::{ForLoop, Integer, PatternId, Walked};

use crate::code::statements::{self, Code, Target};

/// The names of a counting loop over a range.
struct RangeNames {
    number: String,
    last: String,
    step: String,
    more: String,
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

/// The names of a loop over a queue.
struct QueueNames {
    front: String,
    back: String,
    front_at: String,
    remaining: String,
    position: String,
    count: String,
    item: String,
}

impl Code<'_> {
    /// The code of a recognized `for` loop: its items are evaluated once, and then the loop runs.
    pub(crate) fn emit_known_loop(&self, found: &ForLoop, depth: usize) -> String {
        let mut text = self.step(found.kept, depth);
        let loop_code = match found.kind {
            Walked::Range(integer) => self.counting_range(found, integer, depth),
            Walked::Array => self.counting_array(found, depth),
            Walked::List => self.counting_list(found, depth),
            Walked::Queue => self.counting_queue(found, depth),
            // Core writes these as loops over arrays (`Program::with_loops_over_leaves`).
            Walked::Map | Walked::Set | Walked::SortedMap | Walked::SortedSet => String::new(),
        };
        text.push_str(&loop_code);
        text
    }

    /// A loop over a range of whole numbers.
    fn counting_range(&self, found: &ForLoop, integer: Integer, depth: usize) -> String {
        let space = statements::indent(depth);
        let items = self.variable(found.items);
        let id = found.id.0;
        let names = RangeNames {
            number: format!("$$number{id}"),
            last: format!("$$last{id}"),
            step: format!("$$step{id}"),
            more: format!("$$more{id}"),
        };
        let (number, last) = (&names.number, &names.last);
        // The step is a `u64`, which is a `BigInt`.
        let is_big = matches!(integer, Integer::I64 | Integer::U64);
        let step = if is_big {
            format!("{items}.step")
        } else {
            format!("Number({items}.step)")
        };
        let mut text = format!(
            "{space}let {number} = {items}.first;\n\
             {space}const {last} = {items}.last;\n\
             {space}const {name} = {last} < {number} ? -{step} : {step};\n\
             {space}let {more} = !{items}.is_empty;\n",
            name = names.step,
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
        let (number, last) = (&names.number, &names.last);
        let (step, more) = (&names.step, &names.more);
        let mut text = self.bind_item(found.item, number, depth);
        write!(
            text,
            "{space}if ({number} === {last}) {{\n\
             {inside}{more} = false;\n\
             {space}}} else {{\n\
             {inside}{number} = {number} + {step};\n\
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

    /// A loop over a queue, through its front elements and then its back.
    fn counting_queue(&self, found: &ForLoop, depth: usize) -> String {
        let space = statements::indent(depth);
        let items = self.variable(found.items);
        let id = found.id.0;
        let names = QueueNames {
            front: format!("$$front{id}"),
            back: format!("$$back{id}"),
            front_at: format!("$$frontAt{id}"),
            remaining: format!("$$remaining{id}"),
            position: format!("$$position{id}"),
            count: format!("$$count{id}"),
            item: format!("$$item{id}"),
        };
        let front = &names.front;
        let back = &names.back;
        let front_at = &names.front_at;
        let remaining = &names.remaining;
        let position = &names.position;
        let count = &names.count;
        let mut text = format!(
            "{space}const {front} = {items}.front;\n\
             {space}const {back} = {items}.back;\n\
             {space}const {front_at} = {items}.front_at;\n\
             {space}const {remaining} = {front}.length - {front_at};\n\
             {space}const {count} = {items}.count;\n\
             {space}let {position} = 0;\n",
        );
        let condition = format!("{position} < {count}");
        let write = || self.queue_round(found, &names, depth + 1);
        text.push_str(&self.counted_loop(found.id, &condition, depth, write));
        text
    }

    /// One round of a queue: reads the element, moves on, and runs the body.
    fn queue_round(&self, found: &ForLoop, names: &QueueNames, depth: usize) -> String {
        let space = statements::indent(depth);
        let (front, back, front_at, remaining, position, item) = (
            &names.front,
            &names.back,
            &names.front_at,
            &names.remaining,
            &names.position,
            &names.item,
        );
        let mut text = format!(
            "{space}const {item} = {position} < {remaining} ? {front}[{front_at} + {position}] : {back}[{position} - {remaining}];\n\
             {space}{position} = {position} + 1;\n"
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
