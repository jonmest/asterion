//! Random programs about the order in which things happen: effects and their handlers, code after
//! `resume`, clauses that stop, `defer`, failures, and leaving loops and functions early, together
//! with variables whose arrays, records, and maps change in place, streams, and traits whose
//! implementations choose types.
//!
//! Everything that such a program does is written with `Tell.tell`, so two targets that do the same
//! things in another order print something else.

mod blocks;
mod changes;
mod handlers;
mod parts;
mod streams;
mod values;

use std::fmt::Write as _;

use super::numbers::Random;
use parts::{Scope, Signature, Tasks, Type, TypeParameter, Writer};

/// The types, effects, and functions that every such program has.
const LIBRARY: &str = include_str!("library.txt");

/// Another module of every such program, which has effects and a type with the names of those above.
pub(crate) const NAMES: &str = include_str!("names.txt");

/// Writes a program for `seed`.
pub(crate) fn generate(seed: u64) -> String {
    let mut writer = Writer::new(Random::new(seed));
    if seed.is_multiple_of(3) {
        writer.tasks = Tasks::Here;
    }
    let mut text = String::new();
    if writer.tasks == Tasks::Here {
        text.push_str("import std/async (Async)\nimport std/time (Duration)\n");
    }
    text.push_str(LIBRARY);
    let count = 2 + writer.below(3);
    for position in 0..count {
        let function = function(&mut writer, position);
        text.push_str(&function);
    }
    text.push_str(&main(&mut writer));
    text
}

/// A function that can call the ones before it, and sometimes itself.
fn function(writer: &mut Writer, position: usize) -> String {
    writer.pick_type_parameter();
    let result = Type::any(writer);
    let calls_itself = writer.below(3) == 0;
    let mut scope = Scope::of_function(result);
    let mut parameters = Vec::new();
    let mut types = Vec::new();
    if calls_itself {
        scope.add("rounds", Type::Int);
        parameters.push("rounds: i32".to_owned());
        types.push(Type::Int);
    }
    if writer.is_generic() {
        scope.add("own", Type::Own);
        parameters.push("own: T".to_owned());
        types.push(Type::Own);
    }
    for at in 0..=writer.below(3) {
        let ty = Type::any(writer);
        let name = format!("p{at}");
        scope.add(&name, ty);
        parameters.push(format!("{name}: {}", ty.text()));
        types.push(ty);
    }
    let name = format!("f{position}");
    let signature = Signature {
        name: name.clone(),
        parameters: types,
        result,
        calls_itself,
    };
    writer.budget = 14;
    let mut body = String::new();
    if calls_itself {
        let first = writer.value(&scope, result, 1);
        writeln!(body, "if rounds <= 0 {{ return {first} }}").ok();
    }
    body.push_str(&writer.statements(&mut scope, 6));
    // A type parameter that changes from call to call would never end in code for one type.
    let own = writer.is_generic().then_some(Type::Own);
    let last = if calls_itself && writer.below(2) == 0 {
        writer.call(&scope, &signature, "rounds - 1", own)
    } else if calls_itself {
        let again = writer.call(&scope, &signature, "rounds - 1", own);
        scope.add("again", result);
        let after = writer.statements(&mut scope, 2);
        let value = writer.value(&scope, result, 2);
        format!("let again = {again}\nlet _ = again\n{after}{value}")
    } else {
        writer.value(&scope, result, 2)
    };
    writer.functions.push(signature);
    let is_generic = writer.is_generic().then_some("[T: Weigh + Ord + Debug]");
    let bounds = is_generic.unwrap_or_default();
    let effects = effects(writer);
    format!(
        "fn {name}{bounds}({}) -> {} does {effects} {{\n{body}{last}\n}}\n\n",
        parameters.join(", "),
        result.text()
    )
}

/// The effects of each function.
fn effects(writer: &Writer) -> &'static str {
    if writer.tasks == Tasks::Here {
        "Async, Ask, Tell, Fail[String], Fail[i32]"
    } else {
        "Ask, Tell, Fail[String], Fail[i32]"
    }
}

/// Calls each function twice, and prints everything that they tell.
fn main(writer: &mut Writer) -> String {
    writer.type_parameter = TypeParameter::Absent;
    let scope = Scope::empty();
    let mut calls = String::new();
    for signature in writer.functions.clone() {
        for _ in 0..2 {
            let rounds = writer.below(4).to_string();
            let own = Type::weighed(writer);
            let call = writer.call(&scope, &signature, &rounds, Some(own));
            let bias = writer.below(50);
            let result = if signature.result == Type::Own {
                own
            } else {
                signature.result
            };
            let text = result.text();
            write!(
                calls,
                "{{\nwith answering({bias})\n\
                 let found: Result[Result[{text}, String], i32] = attempt {{\n\
                 let inner: Result[{text}, String] = {call}\ninner\n}}\n\
                 Tell.tell(\"{} gives ${{found.debug()}}\")\n}}\n",
                signature.name
            )
            .ok();
        }
    }
    let calls = if writer.tasks == Tasks::Here {
        format!("async.simulated {{\n{calls}}}\n")
    } else {
        calls
    };
    format!(
        "fn main() -> Unit does Console {{\nhandle {{\n{calls}}} {{\n\
         Tell.tell(text) => {{\nprint_line(text)\nresume(())\n}}\n}}\n}}\n"
    )
}
