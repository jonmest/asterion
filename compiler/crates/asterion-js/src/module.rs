//! Whole programs.

use asterion_core::{Function, Program, Test};
use asterion_span::{ItemId, UnorderedMap};

use crate::code::Code;
use crate::names::Names;
use crate::values;

const RUNTIME: &str = include_str!("runtime.js");

/// A JavaScript module that runs all tests of a program. It prints the result of each one, and ends
/// with an exit code other than zero if one of them fails.
#[must_use]
pub fn tests(program: &Program) -> String {
    let functions = function_names(program);
    let mut text = RUNTIME.to_owned();
    for function in &program.functions {
        text.push('\n');
        text.push_str(&declaration(function, &functions));
    }
    text.push_str("\n$.test([\n");
    for test in &program.tests {
        text.push_str(&entry(test, &functions));
    }
    text.push_str("]);\n");
    text
}

/// Functions start with `$`, so that no variable hides them.
fn function_names(program: &Program) -> UnorderedMap<ItemId, String> {
    let mut names = Names::default();
    let mut functions = UnorderedMap::default();
    for function in &program.functions {
        let name = names.unique(&format!("${}", function.name));
        functions.insert(function.id, name);
    }
    functions
}

fn declaration(function: &Function, functions: &UnorderedMap<ItemId, String>) -> String {
    let code = Code::new(&function.body, Some(function.id), functions);
    let parameters = code.parameters().join(", ");
    let name = code.function(function.id);
    format!("function {name}({parameters}) {{\n{}}}\n", code.body(1))
}

fn entry(Test { module, name, body }: &Test, functions: &UnorderedMap<ItemId, String>) -> String {
    let name = values::string(&format!("{module}: {name}"));
    let code = Code::new(body, None, functions).body(3);
    format!("  {{\n    name: {name},\n    run: () => {{\n{code}    }},\n  }},\n")
}
