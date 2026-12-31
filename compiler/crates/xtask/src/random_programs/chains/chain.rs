//! The chains of a program, and what is done with their results.

use std::fmt::Write as _;

use super::closures::{self, Code, Element};
use super::pick;
use crate::random_programs::numbers::Random;

/// The statements of a function, so far.
pub(super) struct Chains<'program> {
    pub(super) rng: &'program mut Random,
    pub(super) text: String,
    /// The number of the next variable.
    next: usize,
}

/// Code that gives an array, or something else that has elements.
struct Array {
    code: String,
    element: Element,
}

impl<'program> Chains<'program> {
    pub(super) fn new(rng: &'program mut Random) -> Self {
        Self {
            rng,
            text: String::new(),
            next: 0,
        }
    }

    /// Adds a chain, and shows its result.
    pub(super) fn step(&mut self) {
        let array = self.array();
        let name = format!("v{}", self.next);
        self.next += 1;
        match self.rng.below(12) {
            0..6 => {
                let end = self.end(array);
                writeln!(self.text, "  let {name} = {end}").ok();
                writeln!(self.text, "  print_line(\"{name} ${{{name}.debug()}}\")").ok();
            }
            6 => self.used_twice(&name, &array),
            7 | 8 => self.named(&name, &array),
            9 => self.early(&name),
            _ => self.looped(array),
        }
        writeln!(self.text, "  print_line(\"${{seen}} ${{other}}\")").ok();
    }

    /// Where the elements come from, and the steps that change them.
    fn array(&mut self) -> Array {
        let [low, high] = [self.rng.range(-2, 3), self.rng.range(-2, 8)];
        let (code, element) = match self.rng.below(12) {
            0..5 => ("a".to_owned(), Element::Number),
            5 => ("b".to_owned(), Element::Number),
            6 => (format!("({low}i64..{high})"), Element::Number),
            7 => (format!("({low}i64..={high})"), Element::Number),
            8 => (format!("({low}i64..{high}).step_by(2)"), Element::Number),
            9 => ("a.zip(b)".to_owned(), Element::Pair),
            10 => ("a.enumerate()".to_owned(), Element::Placed),
            _ => ("doubled(b)".to_owned(), Element::Number),
        };
        let mut array = Array { code, element };
        for _ in 0..=self.rng.below(3) {
            array = self.with_step(array);
        }
        array
    }

    fn with_step(&mut self, Array { code, element }: Array) -> Array {
        let pattern = element.pattern();
        let choice = self.rng.below(16);
        let (step, given) = match choice {
            0..5 => {
                let made = closures::number(self.rng, element, 1);
                (call("map", pattern, &made), Element::Number)
            }
            5..9 => {
                let made = closures::condition(self.rng, element, 1);
                (call("filter", pattern, &made), element)
            }
            9 => {
                let Code { text, fails } = closures::condition(self.rng, element, 0);
                let text = format!("if {text} {{ Some({}) }} else {{ None }}", plain(element));
                (
                    call("filter_map", pattern, &Code { text, fails }),
                    Element::Number,
                )
            }
            10 => {
                let Code { text, fails } = closures::number(self.rng, element, 0);
                let text = format!("[{}, {text}]", plain(element));
                (
                    call("flat_map", pattern, &Code { text, fails }),
                    Element::Number,
                )
            }
            11 if element == Element::Number => (".enumerate()".to_owned(), Element::Placed),
            12 if element == Element::Number => (".zip(b)".to_owned(), Element::Pair),
            13 => (
                format!(".map(fn({pattern}) \"t${{{}}}\")", plain(element)),
                Element::Text,
            ),
            14 => {
                let Code { text, fails } = closures::number(self.rng, element, 0);
                let text = format!("Item {{ name: \"i\", count: {text} }}");
                (call("map", pattern, &Code { text, fails }), Element::Item)
            }
            _ => {
                let step = pick(self.rng, &[".take(3)", ".skip(1)", ".reverse()", ""]);
                (step.to_owned(), element)
            }
        };
        // A range has no `take`, and a `step` without a name is none.
        let code = if code.ends_with(')') && !code.contains('.') || code.starts_with('(') {
            format!("{code}.map(fn(n) n)")
        } else {
            code
        };
        Array {
            code: format!("{code}{step}"),
            element: given,
        }
    }

    /// What reads the elements of an array and gives one value.
    fn end(&mut self, Array { code, element }: Array) -> String {
        let pattern = element.pattern();
        let name = pick(self.rng, &["find", "any", "all", "count", "count"]);
        match self.rng.below(12) {
            0..3 if element == Element::Number => format!("{code}.sum()"),
            3 if element == Element::Number => format!("total({code})"),
            4 if element == Element::Number => format!("{code}.max()"),
            5 => format!("{code}.len()"),
            6 => code,
            7 | 8 => {
                let Code { text, fails } = closures::number(self.rng, element, 0);
                let text = format!("{{ let more: i64 = {text}; sum + more }}");
                let question = if fails { "?" } else { "" };
                format!("{code}.fold(0, fn(sum: i64, {pattern}) {text}){question}")
            }
            _ => {
                let made = closures::condition(self.rng, element, 0);
                format!("{code}{}", call(name, pattern, &made))
            }
        }
    }

    /// A chain that finds what it looks for before the last element, which is so large that the first step mostly panics.
    fn early(&mut self, name: &str) {
        let change = pick(self.rng, &["n * 3", "n + 900", "n * n", "n % 7", "0 - n"]);
        let ends = [
            "find(fn(n) n > 2)",
            "any(fn(n) n != 1)",
            "all(fn(n) n > 9)",
            "find_map(fn(n) if n > 3 { Some(n) } else { None })",
        ];
        let end = pick(self.rng, &ends);
        let between = pick(
            self.rng,
            &["", ".filter(fn(n) n != 4)", ".map(fn(n) n - 1)"],
        );
        writeln!(
            self.text,
            "  let {name} = a.concat([9223372036854775000]).map(fn(n) {change}){between}.{end}\n  \
             print_line(\"{name} ${{{name}.debug()}}\")"
        )
        .ok();
    }

    /// An array with a name that one chain reads.
    fn named(&mut self, name: &str, array: &Array) {
        let element = array.element;
        writeln!(self.text, "  let {name} = {}", array.code).ok();
        let end = self.end(Array {
            code: name.to_owned(),
            element,
        });
        writeln!(self.text, "  print_line(\"{name} ${{({end}).debug()}}\")").ok();
    }

    /// An array that is used once more after a chain read it.
    fn used_twice(&mut self, name: &str, array: &Array) {
        self.named(name, array);
        let more = pick(self.rng, &["len()", "debug()", "first().debug()"]);
        writeln!(self.text, "  print_line(\"again ${{{name}.{more}}}\")").ok();
    }

    /// A loop that a person writes. It can leave early.
    fn looped(&mut self, Array { code, element }: Array) {
        let pattern = element.pattern();
        let number = closures::number(self.rng, element, 1).text;
        let condition = closures::condition(self.rng, element, 0).text;
        let leaves = pick(
            self.rng,
            &[
                "seen += 1",
                "break",
                "continue",
                "return found",
                "print_line(\"here\")",
                "other = seen",
            ],
        );
        writeln!(
            self.text,
            "  let mut kept: Array[i64] = []\n  for {pattern} in {code} {{\n    let found: i64 = {number}\n    \
             if {condition} {{ {leaves} }}\n    seen += found % 10\n    kept = kept.push(found)\n  }}\n  \
             print_line(kept.debug())"
        )
        .ok();
    }
}

/// `.map(fn(n) ..)`, with a `?` if the closure can fail.
fn call(name: &str, pattern: &str, Code { text, fails }: &Code) -> String {
    let question = if *fails { "?" } else { "" };
    format!(".{name}(fn({pattern}) {text}){question}")
}

/// A number from an element, which cannot fail.
fn plain(element: Element) -> &'static str {
    match element {
        Element::Number | Element::Pair => "n",
        Element::Placed => "m",
        Element::Text => "t.byte_len().to_i64()",
        Element::Item => "item.count",
    }
}
