//! Statements that give the variables of a program other values.

use std::fmt::{self, Write as _};

use super::super::numbers::Random;
use super::numbers::{self, Width};

/// Adds a statement. `depth` says how many more statements can be in it.
pub(super) fn step(rng: &mut Random, text: &mut String, depth: u32) {
    let width = numbers::any_width(rng);
    let variable = numbers::variable(rng, width);
    let value = numbers::number(rng, width, 2);
    match rng.below(if depth == 0 { 7 } else { 13 }) {
        0 | 1 => writeln!(text, "  {variable} = {value}"),
        2 => {
            let operator = if rng.below(2) == 0 { "+=" } else { "*=" };
            writeln!(text, "  {variable} {operator} {value}")
        }
        3 => record(rng, text),
        4 => {
            let array = array_of(width);
            writeln!(text, "  {array}[1] = {value}\n  {variable} = {array}[2]")
        }
        5 => {
            let function = match width {
                Width::Wide => "order",
                Width::Narrow => "order_narrow",
            };
            let other = numbers::number(rng, width, 1);
            writeln!(text, "  i0 = (i0 + {function}({value}, {other})) % 100")
        }
        6 if rng.below(2) == 0 => writeln!(text, "  i0 = mixed(i0 + pair.count) % 100"),
        6 => writeln!(
            text,
            "  i0 = match ({value}).try_to_i32() {{ Some(n) => n.to_i64() % 100, None => -1 }}"
        ),
        7 => branch(rng, text, depth),
        8 => {
            writeln!(text, "  for _ in 0..{} {{", 1 + rng.below(4)).ok();
            step(rng, text, depth - 1);
            step(rng, text, depth - 1);
            writeln!(text, "  }}")
        }
        9 => {
            writeln!(text, "  let change = fn() {{").ok();
            step(rng, text, 0);
            writeln!(
                text,
                "    {variable} = {value}\n  }}\n  change()\n  change()"
            )
        }
        10 => asked(rng, text, width),
        _ => left(rng, text, depth),
    }
    .ok();
}

fn array_of(width: Width) -> &'static str {
    match width {
        Width::Wide => "ws",
        Width::Narrow => "ns",
    }
}

fn record(rng: &mut Random, text: &mut String) -> fmt::Result {
    if rng.below(2) == 0 {
        let narrow = numbers::number(rng, Width::Narrow, 1);
        return writeln!(
            text,
            "  pair = {{ ..pair, narrow: {narrow}, count: pair.count + 1 }}"
        );
    }
    let wide = numbers::number(rng, Width::Wide, 1);
    writeln!(text, "  pair.wide = {wide}")
}

fn branch(rng: &mut Random, text: &mut String, depth: u32) -> fmt::Result {
    writeln!(text, "  if {} {{", numbers::condition(rng, 1))?;
    step(rng, text, depth - 1);
    writeln!(text, "  }} else {{")?;
    step(rng, text, depth - 1);
    writeln!(text, "  }}")
}

/// A `handle` whose clauses calculate, and change variables of the code around it.
fn asked(rng: &mut Random, text: &mut String, width: Width) -> fmt::Result {
    let (variable, start) = (
        numbers::variable(rng, width),
        numbers::number(rng, width, 1),
    );
    let function = match width {
        Width::Wide => "asked_wide",
        Width::Narrow => "asked_narrow",
    };
    let (wide, narrow) = (
        numbers::number(rng, Width::Wide, 1),
        numbers::number(rng, Width::Narrow, 1),
    );
    let rounds = 1 + rng.below(3);
    writeln!(
        text,
        "  {variable} = handle {function}({start}, {rounds}) {{"
    )?;
    writeln!(text, "    Ask.wide(x) => {{ w1 = x; x + {wide} }}")?;
    writeln!(
        text,
        "    Ask.narrow(x) => {{ n1 = x; x - {narrow} }}\n  }}"
    )
}

/// Three `handle` around each other whose results have other types. Code in them can leave each one.
fn left(rng: &mut Random, text: &mut String, depth: u32) -> fmt::Result {
    let (wide, narrow) = (
        numbers::variable(rng, Width::Wide),
        numbers::variable(rng, Width::Narrow),
    );
    let result = |rng: &mut Random, width| numbers::number(rng, width, 1);
    writeln!(
        text,
        "  let said = handle {{\n  {narrow} = handle {{\n  {wide} = handle {{"
    )?;
    leave(rng, text, "LeaveWide.wide", Width::Wide)?;
    step(rng, text, depth - 1);
    leave(rng, text, "LeaveNarrow.narrow", Width::Narrow)?;
    writeln!(
        text,
        "  if i0 % 5 == 1 {{ LeaveText.text(\"left ${{i0}}\") }}"
    )?;
    writeln!(text, "  {}\n  }} {{", result(rng, Width::Wide))?;
    writeln!(
        text,
        "  LeaveWide.wide(x) => stop x + {}\n  }}",
        result(rng, Width::Wide)
    )?;
    if rng.below(2) == 0 {
        writeln!(text, "  if i0 % 3 == 0 {{ LeaveText.text(\"late\") }}")?;
    }
    writeln!(text, "  {}\n  }} {{", result(rng, Width::Narrow))?;
    writeln!(
        text,
        "  LeaveNarrow.narrow(x) => stop x * {}\n  }}",
        result(rng, Width::Narrow)
    )?;
    writeln!(
        text,
        "  \"whole\"\n  }} {{\n  LeaveText.text(x) => stop x\n  }}"
    )?;
    writeln!(text, "  print_line(said)")
}

fn leave(rng: &mut Random, text: &mut String, how: &str, width: Width) -> fmt::Result {
    let (condition, value) = (numbers::condition(rng, 1), numbers::number(rng, width, 1));
    writeln!(text, "  if {condition} {{ {how}({value}) }}")
}
