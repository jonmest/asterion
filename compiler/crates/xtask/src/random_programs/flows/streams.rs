//! Streams, which do each step only when the next value is asked for, and traits whose
//! implementations choose types.

use std::fmt::Write as _;

use super::parts::{Scope, Tasks, Type, Writer};

/// Whether reading from a stream can fail.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    Fails,
    Works,
}

impl Writer {
    /// A value that goes through a function for each `Shelf`, or `None` for a type that has no such way.
    pub(super) fn by_shelf(&mut self, scope: &Scope, ty: Type, depth: u32) -> Option<String> {
        let value = |writer: &mut Self, ty| writer.value(scope, ty, depth);
        let first = self.once_in(2);
        Some(match ty {
            Type::Int if first => {
                let tree = value(self, Type::Tree);
                format!("total(Walk {{ tree: {tree} }})")
            }
            Type::Int => {
                let from = [Type::Crate, Type::Ints].get(self.below(2)).copied();
                let from = value(self, from.unwrap_or(Type::Ints));
                format!("newest({from}, {})", value(self, Type::Int))
            }
            Type::Crate if first => {
                let from = [Type::Tree, Type::Crates].get(self.below(2)).copied();
                let from = value(self, from.unwrap_or(Type::Tree));
                format!("newest({from}, {})", value(self, Type::Crate))
            }
            Type::Crate => {
                let from = value(self, Type::Ints);
                format!("moved({from}, {})", value(self, Type::Crate))
            }
            Type::Crates => {
                let from = value(self, Type::Tree);
                format!("moved({from}, {})", value(self, Type::Crates))
            }
            Type::Tree => {
                let from = value(self, Type::Crates);
                format!("moved({from}, {})", value(self, Type::Tree))
            }
            Type::Ints => {
                let tree = value(self, Type::Tree);
                let limit = self.number();
                format!("Walk {{ tree: {tree} }}.filter(fn(x) x > {limit})")
            }
            Type::Text => {
                let one = value(self, Type::Crate);
                format!(
                    "labels({one}, {}).{}",
                    value(self, Type::Crate),
                    self.below(2)
                )
            }
            Type::Maybe => {
                let one = value(self, Type::Tree);
                format!(
                    "labels({one}, {}).{}",
                    value(self, Type::Tree),
                    self.below(2)
                )
            }
            Type::Own => {
                let one = value(self, Type::Own);
                let other = value(self, Type::Own);
                format!("newest([{one}].with_item({other}), {one})")
            }
            Type::Pair | Type::Table => return None,
        })
    }

    /// Numbers that go through a stream, or `None` for a type that has no such way.
    pub(super) fn by_stream(&mut self, scope: &Scope, ty: Type, depth: u32) -> Option<String> {
        if !matches!(ty, Type::Int | Type::Ints | Type::Maybe) || scope.loops > 1 {
            return None;
        }
        let reading = self.reading(scope);
        let stream = self.stream(scope, reading, depth);
        let name = self.fresh();
        let sign = if reading == Reading::Fails { "?" } else { "" };
        let last = if ty == Type::Ints {
            let most = 1 + self.below(8);
            format!("{name}.to_array(most: {most}){sign}.unwrap_or([])")
        } else if ty == Type::Maybe {
            let found = self.fresh();
            format!(
                "match {name}.next(){sign} {{\n\
                 Some(({found}, rest)) => {{\n\
                 Tell.tell(\"first ${{{found}}}\")\n\
                 let {found} = rest.next(){sign}\nrest.close(){sign}\n{found}.map(fn(it) it.0)\n}}\n\
                 None => {{\n{name}.close(){sign}\nNone\n}}\n}}"
            )
        } else {
            let start = self.value(scope, Type::Int, 0);
            // The second loop begins again.
            let again = if self.once_in(4) {
                format!("Tell.tell(\"${{{name}.take(2).to_array(){sign}.debug()}}\")\n")
            } else {
                String::new()
            };
            format!("{again}{name}.fold({start}, fn(sum, x) (sum * 3 + x) % 1009){sign}")
        };
        Some(format!(
            "{{\n{}{last}\n}}",
            declared(&name, reading, &stream)
        ))
    }

    /// What is before a loop through a stream, and what stands after its `in`.
    pub(super) fn stream_in_a_loop(&mut self, scope: &Scope) -> (String, String) {
        let reading = self.reading(scope);
        let stream = self.stream(scope, reading, 1);
        let name = self.fresh();
        let sign = if reading == Reading::Fails { "?" } else { "" };
        (declared(&name, reading, &stream), format!("{name}{sign}"))
    }

    fn reading(&mut self, scope: &Scope) -> Reading {
        if scope.fails && self.once_in(3) {
            Reading::Fails
        } else {
            Reading::Works
        }
    }

    /// A stream of numbers with some steps after each other.
    fn stream(&mut self, scope: &Scope, reading: Reading, depth: u32) -> String {
        // It keeps its functions, so they share no variable that changes, and it does not wait.
        let mut inner = scope.unchanging();
        inner.fails = false;
        inner.loops += 2;
        let tasks = self.tasks;
        if tasks == Tasks::Here {
            self.tasks = Tasks::Elsewhere;
        }
        let mut stream = self.source(&inner, depth);
        for _ in 0..=self.below(3) {
            let step = self.step(&inner, depth);
            stream.push_str(&step);
        }
        if reading == Reading::Fails {
            let (rest, word) = (self.below(4), self.word());
            write!(
                stream,
                ".map(fn(x) if x % 4 == {rest} {{ Fail.raise(\"{word}\") }} else {{ x }})"
            )
            .ok();
            let step = self.step(&inner, depth);
            stream.push_str(&step);
        }
        self.tasks = tasks;
        stream
    }

    fn source(&mut self, scope: &Scope, depth: u32) -> String {
        if self.once_in(3) {
            return format!(
                "Stream.from_items({})",
                self.value(scope, Type::Ints, depth)
            );
        }
        let (word, first, last) = (self.word(), self.below(3), self.below(9));
        format!("counted(\"{word}\", {first}, {last})")
    }

    fn step(&mut self, scope: &Scope, depth: u32) -> String {
        let name = self.fresh();
        let mut inner = scope.clone();
        inner.add(&name, Type::Int);
        match self.below(11) {
            0 | 1 => {
                let tell = self.statements(&mut inner, 1);
                let change = self.value(&inner, Type::Int, depth);
                format!(".map(fn({name}) {{\nlet _ = {name}\n{tell}{change}\n}})")
            }
            2 => {
                let condition = self.condition(&inner, depth);
                format!(".filter(fn({name}) {{\nlet _ = {name}\n{condition}\n}})")
            }
            3 => {
                let condition = self.condition(&inner, depth);
                format!(".take_while(fn({name}) {{\nlet _ = {name}\n{condition}\n}})")
            }
            4 => {
                let items = self.value(&inner, Type::Ints, depth);
                format!(".flat_map(fn({name}) {{\nlet _ = {name}\n({items}).take(3)\n}})")
            }
            5 => format!(".take({})", self.below(5)),
            6 => format!(".skip({})", self.below(4)),
            7 => format!(".concat({})", self.source(scope, depth)),
            8 => format!(
                ".zip({}).map(fn({name}) ({name}.0 * 3 + {name}.1) % 1009)",
                self.source(scope, depth)
            ),
            9 => format!(".enumerate().map(fn({name}) {name}.0.to_i32() * 10 + {name}.1)"),
            _ => format!(
                ".chunks({}).map(fn({name}) {name}.weight())",
                1 + self.below(3)
            ),
        }
    }
}

fn declared(name: &str, reading: Reading, stream: &str) -> String {
    let effects = match reading {
        Reading::Fails => "Ask, Tell, Fail[String]",
        Reading::Works => "Ask, Tell",
    };
    format!("let {name}: Stream[i32, ({effects})] = {stream}\n")
}
