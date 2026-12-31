//! Many functions of which each gives on what the next one gives. The first one has to know of all their variants.

use std::fmt::Write as _;

use super::super::numbers::Random;

/// How many variants the type has.
const VARIANTS: u64 = 24;

/// Writes the type and the functions, in either order. Gives statements that call the first one and open the result.
pub(super) fn write(rng: &mut Random, text: &mut String) -> String {
    let variants: Vec<String> = (0..VARIANTS)
        .map(|at| variant(at, "i64", "String"))
        .collect();
    writeln!(text, "\ntype Many = {}", variants.join(" | ")).ok();
    let count = 2 + rng.below(30);
    // In half of the programs most give the same, and something else comes from the last one only.
    let is_mixed = rng.below(2) == 0;
    let new_value = |at| variant(at % VARIANTS, "number", "\"t${number}\"");
    let mut links = vec![link("start", 1000, None, "chain0(left, number)")];
    for at in 0..count {
        let own = if is_mixed || at + 1 == count { at } else { 0 };
        let last = if at + 1 == count {
            new_value(at + 1)
        } else {
            format!("chain{}(left - 1, number + 1)", at + 1)
        };
        let own = new_value(own);
        links.push(link(&format!("chain{at}"), 100, Some(&own), &last));
    }
    let start = usize::try_from(rng.below(count)).unwrap_or(0);
    links.swap(0, start);
    if rng.below(2) == 0 {
        links.reverse();
    }
    text.extend(links);
    let mut opened = format!(
        "  for left in 0..{} {{\n    match start(left + 1200, left) {{\n",
        count + 2
    );
    for at in 0..VARIANTS {
        let shown = match at % 4 {
            0 => "${n}",
            1 => "${t}",
            2 => "${t} ${n}",
            _ => "",
        };
        let pattern = variant(at, "n", "t");
        writeln!(opened, "      {pattern} => print_line(\"{at}: {shown}\")").ok();
    }
    opened.push_str("    }\n  }\n");
    opened
}

/// A variant with its fields. They differ, so that a wrong variant gives something else.
fn variant(at: u64, number: &str, text: &str) -> String {
    match at % 4 {
        0 => format!("V{at}({number})"),
        1 => format!("V{at}({text})"),
        2 => format!("V{at}({text}, {number})"),
        _ => format!("V{at}"),
    }
}

/// A function that calls itself while `left` is above `limit`, so that its code does not come to its callers.
fn link(name: &str, limit: u32, own: Option<&str>, last: &str) -> String {
    let own = own.map_or_else(String::new, |own| {
        format!("  if left == 0 {{ return {own} }}\n")
    });
    format!(
        "\nfn {name}(left: i64, number: i64) -> Many {{\n{own}  \
         if left > {limit} {{ return {name}(left - {limit}, number) }}\n  {last}\n}}\n"
    )
}
