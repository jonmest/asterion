//! `fold` with closures that give an array back, which changes in place unless somebody else has it (EXP-07).
//!
//! The closures keep the state, look at an older one, return early, fail, and fold in the fold, so that the
//! compiler has to find out each time who has the array.

use std::fmt::Write as _;

use super::numbers::{self, Random};

/// The types that a program with folds declares.
pub(crate) const TYPES: &str =
    "type Folded = { items: Array[i32], count: i32 } deriving (Debug)\n\n";

/// What a closure can use at some point.
#[derive(Clone)]
struct Scope {
    /// Variables with an array.
    arrays: Vec<String>,
    item: String,
}

/// The code of folds over `source`, which prints what they give, their start, and what was kept.
pub(crate) fn fold(rng: &mut Random, source: &str, tag: usize) -> String {
    let source = match rng.below(4) {
        0 => format!("(0..{})", rng.range(0, 6)),
        1 => format!("Stream.from_items({source})"),
        _ => source.to_owned(),
    };
    let start = format!("f{tag}_start");
    let kept = format!("f{tag}_kept");
    let result = format!("f{tag}");
    let given = match rng.below(3) {
        0 => "[]".to_owned(),
        1 => start.clone(),
        _ => format!("{start}.push({})", rng.range(-3, 3)),
    };
    let is_record = rng.below(3) == 0;
    let scope = Scope {
        arrays: vec![if is_record { "all.items" } else { "all" }.to_owned()],
        item: "item".to_owned(),
    };
    let fails = rng.below(4) == 0;
    // A program that says nothing about its own code: a variable that nobody reads would get a warning.
    let seen = if is_record { "all.count" } else { "all.len()" };
    let mut body = format!("    let _ = {seen}\n    let _ = item\n");
    if fails {
        let (limit, word) = (rng.range(-2, 5), numbers::text_word(rng));
        writeln!(body, "    if item == {limit} {{ Fail.raise(\"{word}\") }}").ok();
    }
    let kind = if is_record { Kind::Record } else { Kind::Array };
    body.push_str(&statements(rng, scope, &kept, kind));
    let (ty, given) = match kind {
        Kind::Record => ("Folded", format!("Folded {{ items: {given}, count: 0 }}")),
        Kind::Array => ("Array[i32]", given),
    };
    let call = format!("{source}.fold({given}, fn(all: {ty}, item: i32) {{\n{body}  }})");
    let call = if fails {
        format!("attempt {{ {call}? }}")
    } else {
        call
    };
    format!(
        "  let {start}: Array[i32] = [{}, {}]\n  \
         let mut {kept}: Array[Array[i32]] = []\n  \
         let {result} = {call}\n  \
         Console.print_line(\"{result}=${{{result}.debug()}} ${{{start}.debug()}} ${{{kept}.debug()}}\")\n",
        rng.range(-6, 6),
        rng.range(-6, 6),
    )
}

#[derive(Clone, Copy)]
enum Kind {
    Array,
    Record,
}

impl Kind {
    /// The state with this array.
    fn state(self, rng: &mut Random, array: &str) -> String {
        match (self, rng.below(3)) {
            (Self::Array, _) => array.to_owned(),
            (Self::Record, 0) => format!("Folded {{ items: {array}, count: all.count + 1 }}"),
            (Self::Record, 1) => format!("{{ all with items: {array}, count: all.count + 1 }}"),
            (Self::Record, _) => format!("{{ all with items: {array} }}"),
        }
    }
}

fn statements(rng: &mut Random, mut scope: Scope, kept: &str, kind: Kind) -> String {
    let mut text = String::new();
    for number in 0..rng.below(4) {
        match rng.below(4) {
            0 => {
                let older = array(rng, &scope, 0);
                writeln!(text, "    {kept} = {kept}.push({older})").ok();
            }
            1 => {
                let made = array(rng, &scope, 1);
                let name = format!("a{number}");
                writeln!(text, "    let {name} = {made}\n    let _ = {name}").ok();
                scope.arrays.push(name);
            }
            2 => {
                let condition = condition(rng, &scope);
                let made = if rng.below(3) == 0 {
                    "all".to_owned()
                } else {
                    let made = array(rng, &scope, 1);
                    kind.state(rng, &made)
                };
                writeln!(text, "    if {condition} {{ return {made} }}").ok();
            }
            _ => {
                let seen = array(rng, &scope, 0);
                writeln!(text, "    Console.print_line(\"${{{seen}.debug()}}\")").ok();
            }
        }
    }
    let made = array(rng, &scope, 2);
    let last = kind.state(rng, &made);
    writeln!(text, "    {last}").ok();
    text
}

/// An array made from one in the scope.
fn array(rng: &mut Random, scope: &Scope, depth: u32) -> String {
    let at = usize::try_from(rng.below(u64::try_from(scope.arrays.len()).unwrap_or(1)));
    let known = at.ok().and_then(|at| scope.arrays.get(at)).cloned();
    let known = known.unwrap_or_else(|| "all".to_owned());
    if depth == 0 {
        return known;
    }
    let from = array(rng, scope, depth - 1);
    match rng.below(10) {
        0 => known,
        1 => format!(
            "{from}.concat([{}, {}])",
            number(rng, scope),
            number(rng, scope)
        ),
        2 => format!("{from}.take({})", rng.range(0, 6)),
        3 => {
            let (condition, other) = (condition(rng, scope), array(rng, scope, depth - 1));
            format!("(if {condition} {{ {from} }} else {{ {other} }})")
        }
        4 => {
            let number = number(rng, scope);
            format!("(if {known}.is_empty() {{ [{number}] }} else {{ {known}.set(0, {number}) }})")
        }
        5 => {
            let (name, item) = (format!("b{depth}"), format!("c{depth}"));
            let mut inner = scope.clone();
            inner.arrays.push(name.clone());
            inner.item.clone_from(&item);
            let made = array(rng, &inner, depth - 1);
            format!(
                "[1, 2].fold({from}, fn({name}: Array[i32], {item}: i32) {{\n      let _ = {name}.len()\n      {made}.push({item})\n    }})"
            )
        }
        _ => format!("{from}.push({})", number(rng, scope)),
    }
}

fn condition(rng: &mut Random, scope: &Scope) -> String {
    let divisor = rng.range(2, 4);
    format!(
        "{} % {divisor} == {}",
        scope.item,
        rng.range(0, divisor - 1)
    )
}

fn number(rng: &mut Random, scope: &Scope) -> String {
    let at = usize::try_from(rng.below(u64::try_from(scope.arrays.len()).unwrap_or(1)));
    let array = at.ok().and_then(|at| scope.arrays.get(at));
    match (rng.below(4), array) {
        (0, _) => rng.range(-9, 9).to_string(),
        (1, Some(array)) => format!("{array}.first().unwrap_or({})", rng.range(-9, 9)),
        (2, Some(array)) => format!("{array}.len().to_i32()"),
        (_, _) => scope.item.clone(),
    }
}
