//! The steps of a program that shares variables.

use std::fmt::Write as _;

use super::kinds::{self, Kind};
use crate::random_programs::numbers::Random;

/// How deep a change can have a step of its own in it.
const DEEPEST: u32 = 2;

/// A `mut` variable that the closures and clauses of the program share.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Variable {
    pub(super) name: &'static str,
    pub(super) kind: Kind,
}

/// The steps, and the code so far.
pub(super) struct Steps<'program> {
    rng: &'program mut Random,
    variables: &'program [Variable],
    pub(super) text: String,
    depth: u32,
}

impl<'program> Steps<'program> {
    pub(super) fn new(rng: &'program mut Random, variables: &'program [Variable]) -> Self {
        Self {
            rng,
            variables,
            text: String::new(),
            depth: 0,
        }
    }

    fn variable(&mut self) -> Variable {
        kinds::pick(self.rng, self.variables)
    }

    /// Adds a step, and shows all variables after it.
    pub(super) fn step(&mut self) {
        let variable = self.variable();
        let step = match self.rng.below(14) {
            0..5 => self.put_back(variable),
            5 => self.put_elsewhere(variable),
            6 | 7 => self.handled(variable),
            8 => self.tried(variable),
            9 => self.deferred(variable),
            10 => self.looped(variable),
            11 => self.of_part(variable),
            12 => self.of_element(variable),
            _ => self.with_name(variable),
        };
        writeln!(self.text, "  {step}").ok();
        for Variable { name, kind } in self.variables {
            let kind = kind.name();
            writeln!(self.text, "  {name} = cut_{kind}({name})").ok();
            writeln!(
                self.text,
                "  print_line(\"{name} ${{read_{kind}({name})}}\")"
            )
            .ok();
        }
    }

    /// One or two statements that give shared variables other values, mostly the variable `most`. They can read
    /// the number `n`.
    fn change(&mut self, most: Variable) -> String {
        let mut statements = Vec::new();
        for _ in 0..=self.rng.below(2) {
            let variable = if self.rng.below(4) == 0 {
                self.variable()
            } else {
                most
            };
            let name = variable.name;
            let value = if self.depth < DEEPEST && self.rng.below(5) == 0 {
                self.depth += 1;
                let value = self.computed(variable, name, variable.kind);
                self.depth -= 1;
                value
            } else {
                variable.kind.changed(self.rng, name, "n")
            };
            let is_small = format!("cut_{}({value})", variable.kind.name());
            let value = if self.depth > 0 { is_small } else { value };
            statements.push(format!("{name} = {value}"));
        }
        statements.join("; ")
    }

    /// The function that a step gives to another one: it changes variables, and gives a number.
    fn closure(&mut self, most: Variable) -> String {
        let code = self.change(most);
        let result = kinds::pick(self.rng, &["n", "n + 1", "n * 2"]);
        format!("fn(n: i64) {{ {code}; {result} }}")
    }

    /// A value of `kind` from the one in `place`, by a function that runs code which changes `variable`.
    fn computed(&mut self, variable: Variable, place: &str, kind: Kind) -> String {
        let is_fitting = !matches!(kind, Kind::Bag | Kind::Shape);
        if is_fitting && self.rng.below(3) == 0 {
            let code = self.change(variable);
            return kind.through_library(self.rng, place, &code);
        }
        let closure = self.closure(variable);
        let name = kind.name();
        match self.rng.below(12) {
            0 | 4 => format!("slowly_{name}({place}, {closure}, 3)"),
            5 | 6 => format!("again_{name}({place}, {closure}, 2)"),
            7 => format!("grow_{name}({place}, reading_{name}({place}, {closure}, 2))"),
            1 => format!("either_{name}({place}, {place}, {closure})"),
            2 => format!("pair_{name}({place}, {closure}).0"),
            3 => format!("either_{name}({place}, small_{name}({place}, {closure}), {closure})"),
            _ => {
                let all = ["small", "before", "held", "taken", "passed"];
                let function = kinds::pick(self.rng, &all);
                format!("{function}_{name}({place}, {closure})")
            }
        }
    }

    /// `v = held(v, fn(n) { v = v.push(..); n })`
    fn put_back(&mut self, variable: Variable) -> String {
        let name = variable.name;
        let value = self.computed(variable, name, variable.kind);
        format!("{name} = {value}")
    }

    /// The same, where the result goes into another variable, and maybe back after that.
    fn put_elsewhere(&mut self, variable: Variable) -> String {
        let (name, kind) = (variable.name, variable.kind.name());
        let value = self.computed(variable, name, variable.kind);
        let back = kinds::pick(
            self.rng,
            &[
                "",
                "; V = other",
                "; V = old",
                "; V = grow_K(other, read_K(old))",
            ],
        );
        let back = back.replace('V', name).replace('K', kind);
        format!(
            "if true {{ let old = {name}; let other = {value}; \
             print_line(\"other ${{read_{kind}(other)}} ${{read_{kind}(old)}} ${{read_{kind}({name})}}\"){back} }}"
        )
    }

    /// A clause changes the variable, before it goes on, after that, or without going on.
    fn handled(&mut self, variable: Variable) -> String {
        let (name, kind) = (variable.name, variable.kind.name());
        let code = self.change(variable);
        let clause = match self.rng.below(6) {
            0 => format!("let result = resume(n + 1); {code}; result"),
            1 => format!("let now = {name}; {code}; if n > 0 {{ stop now }} else {{ n + 2 }}"),
            2 => format!(
                "let now = {name}; {code}; let result = resume(n); grow_{kind}(result, read_{kind}(now))"
            ),
            3 => format!("if n > 1 {{ stop {name} }}; {code}; if n == 0 {{ return n + 3 }}; n + 1"),
            _ => format!("{code}; n + 1"),
        };
        let body = if self.rng.below(3) == 0 {
            let closure = self.closure(variable);
            format!("emitting_{kind}(before_{kind}({name}, {closure}))")
        } else if self.rng.below(2) == 0 {
            format!("asking_{kind}({name}, 2)")
        } else {
            format!("emitting_{kind}({name})")
        };
        format!("{name} = handle {body} {{ Emit.item(n) => {{ {clause} }} }}")
    }

    /// A function that can fail after the variable changed.
    fn tried(&mut self, variable: Variable) -> String {
        let Variable { name, kind } = variable;
        let closure = self.closure(variable);
        let (ty, kind) = (kind.type_text(), kind.name());
        let otherwise = if self.rng.below(2) == 0 {
            name.to_owned()
        } else {
            format!("grow_{kind}({name}, message)")
        };
        format!(
            "if true {{ let tried: Result[{ty}, String] = attempt {{ failing_{kind}({name}, {closure})? }}; \
             {name} = match tried {{ Ok(value) => value, Err(message) => {{ print_line(message); {otherwise} }} }} }}"
        )
    }

    /// Deferred code changes the variable after the block gave it its result.
    fn deferred(&mut self, variable: Variable) -> String {
        let name = variable.name;
        let code = self.change(variable);
        let value = self.computed(variable, name, variable.kind);
        format!("{name} = if true {{ let n = 7; defer {{ {code} }}; {value} }} else {{ {name} }}")
    }

    /// A loop over the value of the variable, whose rounds change the variable.
    fn looped(&mut self, variable: Variable) -> String {
        let name = variable.name;
        let code = self.change(variable);
        let value = self.computed(variable, name, variable.kind);
        let kind = variable.kind.name();
        let over = match variable.kind {
            Kind::Items | Kind::Grid => format!("{name}.take(3)"),
            Kind::Text | Kind::Table | Kind::Bag | Kind::Shape => "[1, 2]".to_owned(),
        };
        format!(
            "for n in 0..2 {{ {code}; for each in {over} {{ {name} = cut_{kind}({value}); let _ = each }} }}"
        )
    }

    /// Only a field of the variable goes to the function, and its result back into the field.
    fn of_part(&mut self, variable: Variable) -> String {
        let name = variable.name;
        let Some((place, kind)) = variable.kind.part(self.rng, name) else {
            return self.put_back(variable);
        };
        let value = self.computed(variable, &place, kind);
        if self.rng.below(2) == 0 {
            format!("{place} = {value}")
        } else {
            let field = place.rsplit('.').next().unwrap_or_default();
            format!("{name} = {{ ..{name}, {field}: {value} }}")
        }
    }

    /// Only an element of the variable goes to the function, and its result back to the same position.
    fn of_element(&mut self, variable: Variable) -> String {
        let name = variable.name;
        let Some(kind) = variable.kind.element() else {
            return self.put_elsewhere(variable);
        };
        let value = self.computed(variable, &format!("{name}[0]"), kind);
        let result = kind.name();
        let kind = variable.kind.name();
        format!(
            "if !{name}.is_empty() {{ let part = {value}; \
             {name} = grow_{kind}({name}, read_{result}(part)) }}"
        )
    }

    /// The closure has a name, and runs more than once.
    fn with_name(&mut self, variable: Variable) -> String {
        let (name, kind) = (variable.name, variable.kind.name());
        let closure = self.closure(variable);
        let start = variable.kind.new_value(self.rng, "3");
        format!(
            "if true {{ let start = {name}; let run = {closure}; let one = held_{kind}(start, run); \
             let two = before_{kind}({start}, run); {name} = either_{kind}(one, two, run) }}"
        )
    }
}
