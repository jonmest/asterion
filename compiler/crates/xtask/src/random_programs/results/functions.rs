//! Functions that call each other and themselves, and what they do with the results.

use std::fmt::Write as _;

use super::super::numbers::Random;
use super::kinds::Kind;

/// The functions of a program.
pub(super) struct Functions<'random> {
    rng: &'random mut Random,
    /// What each one gives back.
    kinds: Vec<Kind>,
}

impl<'random> Functions<'random> {
    pub(super) fn new(rng: &'random mut Random, count: usize) -> Self {
        let mut kinds: Vec<Kind> = Vec::new();
        for _ in 0..count {
            // Two with the same result can give on what the other one gives.
            let same = usize::try_from(rng.below(6)).unwrap_or(0);
            let kind = match kinds.get(same) {
                Some(kind) => *kind,
                None => Kind::any(rng),
            };
            kinds.push(kind);
        }
        Self { rng, kinds }
    }

    pub(super) fn random(&mut self) -> &mut Random {
        self.rng
    }

    fn kind(&self, at: usize) -> Kind {
        self.kinds.get(at).copied().unwrap_or(Kind::Pair)
    }

    /// The text of a call and of what it gives.
    pub(super) fn shown(&self, at: usize, arguments: &str) -> String {
        format!("{}(f{at}({arguments}))", self.kind(at).show())
    }

    fn any(&mut self) -> usize {
        let count = u64::try_from(self.kinds.len()).unwrap_or(1);
        usize::try_from(self.rng.below(count)).unwrap_or(0)
    }

    /// Writes a function. `left` says how many calls can still be inside of each other.
    pub(super) fn write(&mut self, at: usize, text: &mut String) {
        let kind = self.kind(at);
        writeln!(
            text,
            "\nfn f{at}(left: i64, number: i64, text: String) -> {} {{",
            kind.type_text()
        )
        .ok();
        text.push_str("  let mut n = number\n  let mut t = text\n");
        let first = kind.new_value(self.rng, "n", "\"${t}!\"");
        writeln!(text, "  if left <= 0 {{ return {first} }}").ok();
        for step in 0..=self.rng.below(3) {
            self.step(at, step, text);
        }
        let last = self.last(kind);
        writeln!(text, "  {last}\n}}").ok();
    }

    fn call(&mut self) -> (Kind, String) {
        let called = self.any();
        let number = ["n", "n + 1", "small(n * 3)", "number"];
        let position = usize::try_from(self.rng.below(4)).unwrap_or(0);
        let number = number.get(position).copied().unwrap_or("n");
        let given = if self.rng.below(2) == 0 {
            "t"
        } else {
            "\"${n}\""
        };
        (
            self.kind(called),
            format!("f{called}(left - 1, {number}, {given})"),
        )
    }

    fn step(&mut self, at: usize, step: u64, text: &mut String) {
        let (kind, call) = self.call();
        let name = format!("r{step}");
        let show = kind.show();
        match self.rng.below(9) {
            0..=2 => writeln!(text, "  let {name} = {call}\n{}", kind.opened(&name)),
            3 => writeln!(
                text,
                "  let {name} = {call}\n{}  t = short(\"${{t}}${{{show}({name})}}\")",
                kind.opened(&name)
            ),
            4 => writeln!(
                text,
                "  let mut {name} = {call}\n  for i in 0..n % 3 {{\n    if i == 1 {{ {name} = {call} }}\n  }}\n{}",
                kind.opened(&name)
            ),
            5 => writeln!(
                text,
                "  let {name} = kept([{call}], {call})\n  for item in {name} {{ t = short(\"${{{show}(item)}}${{t.byte_len()}}\") }}"
            ),
            6 => writeln!(
                text,
                "  let {name} = if n % 2 == 0 {{ {call} }} else {{ {} }}\n{}",
                kind.new_value(self.rng, "n", "t"),
                kind.opened(&name)
            ),
            7 => writeln!(
                text,
                "  let {name} = fn(m: i64) {{ f{at}(left - 1 - m, m, t) }}\n  t = {}({name}(1))",
                self.kind(at).show()
            ),
            _ => writeln!(
                text,
                "  let {name} = handle {{\n    if n % 3 == 1 {{ Leave.leave(n) }}\n    {call}\n  }} {{\n    \
                 Leave.leave(m) => stop {}\n  }}\n{}",
                kind.new_value(self.rng, "m", "\"left\""),
                kind.opened(&name)
            ),
        }
        .ok();
    }

    /// An object that is inside of what another function gives.
    fn part_of_another(&mut self, kind: Kind) -> Option<String> {
        let around = match kind {
            Kind::Pair => Kind::Deep,
            Kind::Tuple => Kind::Maybe,
            Kind::Deep | Kind::Shape | Kind::Maybe | Kind::Number | Kind::Result => return None,
        };
        let at = self.kinds.iter().position(|other| *other == around)?;
        let call = format!("f{at}(left - 1, n, t)");
        Some(if around == Kind::Deep {
            format!("{call}.pair")
        } else {
            format!("match {call} {{\n    Some(inside) => inside\n    None => (n, t)\n  }}")
        })
    }

    /// What a function gives back in the end.
    fn last(&mut self, kind: Kind) -> String {
        let same: Vec<usize> = (0..self.kinds.len())
            .filter(|at| self.kind(*at) == kind)
            .collect();
        let count = u64::try_from(same.len()).unwrap_or(1);
        let position = usize::try_from(self.rng.below(count)).unwrap_or(0);
        let given_on = format!(
            "f{}(left - 1, n, t)",
            same.get(position).copied().unwrap_or(0)
        );
        let value = kind.new_value(self.rng, "n", "t");
        if self.rng.below(4) == 0
            && let Some(part) = self.part_of_another(kind)
        {
            return part;
        }
        match self.rng.below(8) {
            0 => given_on,
            1 => format!("if n % 2 == 0 {{ {given_on} }} else {{ {value} }}"),
            2 => format!(
                "let last = {given_on}\n{}  if n % 4 == 0 {{ last }} else {{ {value} }}",
                kind.opened("last")
            ),
            // What it is made of changes afterwards.
            3 => format!(
                "let made = {value}\n  n = small(n + 5)\n  t = \"${{n}}\"\n  if n < 0 {{ {given_on} }} else {{ made }}"
            ),
            4 => format!("let mut made = {given_on}\n  if n % 2 == 0 {{ made = {value} }}\n  made"),
            // This one is a part of the program.
            5 => {
                let constant = kind.new_value(self.rng, "7", "\"seven\"");
                format!("if n % 2 == 0 {{ {constant} }} else {{ {value} }}")
            }
            _ => value,
        }
    }
}
