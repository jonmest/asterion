//! The blocks of a program: loops of steps, most of them inside of something that stops or repeats them.

use std::fmt::Write as _;

use super::steps::{Around, Closures, Handled, Steps};
use crate::random_programs::numbers::Random;

/// Writes every variable.
const SHOWN: &str = "\
  print_line(\"${i} ${read_items(items)} | ${read_rows(rows)} | ${read_grid(grid)}\")
  print_line(\"${cube.map(read_grid).join(\" / \")} | ${read_groups(groups)}\")
  print_line(\"state ${read_state(state)}\")
  print_line(\"old ${read_state(old)} | ${read_rows(before)}\")
  print_line(\"kept ${read_grid(kept)}\")
  if kept.len() > 12 { kept = kept.take(4) }
";

/// The blocks of a program, and the code so far.
pub(super) struct Blocks<'program> {
    steps: Steps<'program>,
    closures: Closures,
    pub(super) text: String,
}

impl<'program> Blocks<'program> {
    pub(super) fn new(rng: &'program mut Random) -> Self {
        Self {
            steps: Steps { rng },
            closures: Closures::Some,
            text: String::new(),
        }
    }

    /// Writes all blocks. In a third of the programs, no closure and no clause shares a variable with the steps.
    pub(super) fn write(&mut self) {
        let kind = self.steps.rng.below(3);
        if kind == 0 {
            self.closures = Closures::None;
        }
        if kind == 1 {
            let changed = self.steps.step(Around::default());
            writeln!(self.text, "  let next = fn() {{ i = i + 1; i % 3 }}").ok();
            writeln!(
                self.text,
                "  let bump = fn(n: usize) {{ {changed}; n + 1 }}"
            )
            .ok();
            self.closures = Closures::Declared;
        }
        for _ in 0..3 + self.steps.rng.below(4) {
            let block = self.block();
            writeln!(self.text, "{block}").ok();
            self.text.push_str(SHOWN);
        }
    }

    fn block(&mut self) -> String {
        let kinds = if self.closures == Closures::None {
            8
        } else {
            10
        };
        let inner = match self.steps.rng.below(kinds) {
            0..4 => self.several(Handled::Nothing),
            4 | 5 => self.failing(),
            6 | 7 => self.asking(),
            8 => self.deferring(),
            _ => return self.closure(),
        };
        let rounds = 1 + self.steps.rng.below(6);
        format!("  for n in 0..{rounds} {{ {inner} }}")
    }

    /// One to three steps.
    fn several(&mut self, handled: Handled) -> String {
        let around = Around {
            closures: self.closures,
            handled,
        };
        let count = 1 + self.steps.rng.below(3);
        let steps: Vec<String> = (0..count).map(|_| self.steps.step(around)).collect();
        steps.join("; ")
    }

    /// Steps that can fail in the middle. The loop goes on after that.
    fn failing(&mut self) -> String {
        let steps = self.several(Handled::Failures);
        format!(
            "let done: Result[Unit, String] = attempt {{ {steps}; let _ = checked(n)? }}; \
             if done.is_err() {{ i = i + 1 }}"
        )
    }

    /// Steps that ask in the middle, and once at the end. The clause changes something before or after it goes on, or
    /// does not go on.
    fn asking(&mut self) -> String {
        let steps = self.several(Handled::Questions);
        let around = Around {
            closures: self.closures,
            handled: Handled::Nothing,
        };
        let step = self.steps.step(around);
        let array = self.steps.array(Around::default());
        let clauses = if self.closures == Closures::None {
            2
        } else {
            5
        };
        let clause = match self.steps.rng.below(clauses) {
            0 => "asked + 1".to_owned(),
            1 => "if asked % 3 != 1 { asked } else { stop }".to_owned(),
            2 => format!("if asked == 7 {{ stop }}; {step}; asked"),
            3 => format!("resume(asked); {step}"),
            _ => format!("let now = {array}; resume(asked + 2); {array} = now.push(asked)"),
        };
        format!("handle {{ {steps}; i = Ask.next(i) % 9 }} {{ Ask.next(asked) => {{ {clause} }} }}")
    }

    /// Deferred steps run after the others.
    fn deferring(&mut self) -> String {
        let deferred = self.several(Handled::Nothing);
        let steps = self.several(Handled::Nothing);
        format!("if n < 9 {{ defer {{ {deferred} }}; {steps} }}")
    }

    /// Steps in a closure that runs several times.
    fn closure(&mut self) -> String {
        let steps = self.several(Handled::Nothing);
        let rounds = 1 + self.steps.rng.below(4);
        format!(
            "  if true {{ let run = fn(n: usize) {{ {steps} }}; for n in 0..{rounds} {{ run(n) }} }}"
        )
    }
}
