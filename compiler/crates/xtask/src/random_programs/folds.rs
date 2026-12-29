//! `fold` with closures that give an array back, which changes in place unless somebody else has it (EXP-07).
//!
//! The closures keep the state, look at an older one, return early, fail, and fold in the fold, so that the
//! compiler has to find out each time who has the array. Functions that end by calling themselves do the same
//! (EXP-30).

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
    let kind = Kind::random(rng);
    let (items, seen) = kind.parts();
    let mut scope = Scope {
        arrays: vec![items.to_owned()],
        item: "item".to_owned(),
    };
    let fails = rng.below(4) == 0;
    // A program that says nothing about its own code: a variable that nobody reads would get a warning.
    let mut body = format!("    let _ = {seen}\n    let _ = item\n");
    if fails {
        let (limit, word) = (rng.range(-2, 5), numbers::text_word(rng));
        writeln!(body, "    if item == {limit} {{ Fail.raise(\"{word}\") }}").ok();
    }
    body.push_str(&statements(rng, &mut scope, Some(&kept), kind));
    writeln!(body, "    {}", last(rng, &scope, kind)).ok();
    let (ty, given) = (kind.ty(), kind.first(given));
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

/// A function that ends by calling itself with arrays, and the code of `main` that calls it.
pub(crate) fn rounds(rng: &mut Random, tag: usize) -> (String, String) {
    let kind = Kind::random(rng);
    let ty = kind.ty();
    let (all, seen) = kind.parts();
    let mut scope = Scope {
        arrays: vec![all.to_owned(), "other".to_owned()],
        item: "item".to_owned(),
    };
    // The arguments are calculated in the order of the parameters.
    let order = rng.below(4);
    let in_order = |[item, all, other, kept]: [&str; 4]| match order {
        0 => [item, all, other, kept].join(", "),
        1 => [all, item, kept, other].join(", "),
        2 => [other, kept, all, item].join(", "),
        _ => [kept, other, item, all].join(", "),
    };
    let name = format!("round{tag}");
    let parameters = in_order([
        "item: i32",
        &format!("all: {ty}"),
        "other: Array[i32]",
        "kept: Array[Array[i32]]",
    ]);
    let again = |rng: &mut Random, scope: &Scope| {
        let all = last(rng, scope, kind);
        let other = array(rng, scope, 1);
        let kept = if rng.below(2) == 0 {
            format!("kept.push({})", array(rng, scope, 0))
        } else {
            "kept".to_owned()
        };
        format!("{name}({})", in_order(["item - 1", &all, &other, &kept]))
    };
    let mut body = format!(
        "    let _ = ({seen}, other.len())\n    \
         if item == 0 {{\n      Console.print_line(kept.debug())\n      return all\n    }}\n"
    );
    body.push_str(&statements(rng, &mut scope, None, kind));
    if rng.below(2) == 0 {
        let (condition, again) = (condition(rng, &scope), again(rng, &scope));
        writeln!(body, "    if {condition} {{ return {again} }}").ok();
    }
    writeln!(body, "    {}", again(rng, &scope)).ok();
    let function = format!("fn {name}({parameters}) -> {ty} does Console {{\n{body}}}\n\n");

    let left = rng.range(0, 6).to_string();
    let start = format!("r{tag}_start");
    let given = kind.first(start.clone());
    let call = format!("{name}({})", in_order([&left, &given, &start, "[]"]));
    (function, printed(rng, tag, &call))
}

/// The code of `main` that calls such a function, and shows that the array it began with is as it was.
fn printed(rng: &mut Random, tag: usize, call: &str) -> String {
    let (first, second) = (rng.range(-6, 6), rng.range(-6, 6));
    format!(
        "  let r{tag}_start: Array[i32] = [{first}, {second}]\n  \
         let r{tag} = {call}\n  \
         Console.print_line(\"r{tag}=${{r{tag}.debug()}} ${{r{tag}_start.debug()}}\")\n"
    )
}

#[derive(Clone, Copy)]
enum Kind {
    Array,
    Record,
    Tuple,
}

impl Kind {
    fn random(rng: &mut Random) -> Self {
        match rng.below(3) {
            0 => Self::Array,
            1 => Self::Record,
            _ => Self::Tuple,
        }
    }

    fn ty(self) -> &'static str {
        match self {
            Self::Array => "Array[i32]",
            Self::Record => "Folded",
            Self::Tuple => "(Array[i32], i32)",
        }
    }

    /// The array in the state `all`, and something else in it.
    fn parts(self) -> (&'static str, &'static str) {
        match self {
            Self::Array => ("all", "all.len()"),
            Self::Record => ("all.items", "all.count"),
            Self::Tuple => ("all.0", "all.1"),
        }
    }

    /// The first state, with this array.
    fn first(self, array: String) -> String {
        match self {
            Self::Array => array,
            Self::Record => format!("Folded {{ items: {array}, count: 0 }}"),
            Self::Tuple => format!("({array}, 0)"),
        }
    }

    /// The state with this array.
    fn state(self, rng: &mut Random, array: &str) -> String {
        match (self, rng.below(3)) {
            (Self::Array, _) => array.to_owned(),
            (Self::Tuple, 0) => format!("({array}, all.1)"),
            (Self::Tuple, _) => format!("({array}, all.1 + 1)"),
            (Self::Record, 0) => format!("Folded {{ items: {array}, count: all.count + 1 }}"),
            (Self::Record, 1) => format!("{{ all with items: {array}, count: all.count + 1 }}"),
            (Self::Record, _) => format!("{{ all with items: {array} }}"),
        }
    }
}

/// Steps that keep arrays, look at them, and return early. Without the name of a variable that keeps them, a
/// closure does.
fn statements(rng: &mut Random, scope: &mut Scope, kept: Option<&str>, kind: Kind) -> String {
    let mut text = String::new();
    if matches!(kind, Kind::Tuple) && rng.below(2) == 0 {
        writeln!(
            text,
            "    let (items, count) = all\n    let _ = (items.len(), count)"
        )
        .ok();
        scope.arrays.push("items".to_owned());
    }
    for number in 0..rng.below(4) {
        match rng.below(4) {
            0 => {
                let older = array(rng, scope, 0);
                if let Some(kept) = kept {
                    writeln!(text, "    {kept} = {kept}.push({older})").ok();
                } else {
                    let see = format!("    let c{number} = fn() {older}.debug()");
                    let print = format!("    Console.print_line(c{number}())");
                    writeln!(text, "{see}\n{print}").ok();
                }
            }
            1 => {
                let made = array(rng, scope, 1);
                let name = format!("a{number}");
                writeln!(text, "    let {name} = {made}\n    let _ = {name}").ok();
                scope.arrays.push(name);
            }
            2 => {
                let condition = condition(rng, scope);
                let made = if rng.below(3) == 0 {
                    "all".to_owned()
                } else {
                    let made = array(rng, scope, 1);
                    kind.state(rng, &made)
                };
                writeln!(text, "    if {condition} {{ return {made} }}").ok();
            }
            _ => {
                let seen = array(rng, scope, 0);
                writeln!(text, "    Console.print_line(\"${{{seen}.debug()}}\")").ok();
            }
        }
    }
    text
}

/// The state after a round.
fn last(rng: &mut Random, scope: &Scope, kind: Kind) -> String {
    let made = array(rng, scope, 2);
    kind.state(rng, &made)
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
