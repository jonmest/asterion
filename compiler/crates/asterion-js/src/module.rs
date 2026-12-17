//! Whole programs.

use asterion_core::{Function, Program, Test};
use asterion_span::{ItemId, UnorderedMap};

use crate::code::{Code, Shared};
use crate::effects::calls::HANDLERS;
use crate::effects::handlers::{PAUSE, STOP};
use crate::effects::hidden::HiddenParameters;
use crate::keys::Keys;
use crate::names::Names;
use crate::values;

const RUNTIME: &str = include_str!("runtime.js");

/// A JavaScript module that runs all tests of a program. It prints the result of each one, and ends
/// with an exit code other than zero if one of them fails.
#[must_use]
pub fn tests(program: &Program) -> String {
    let shared = Shared {
        functions: function_names(program),
        keys: Keys::new(program),
        hidden: HiddenParameters::new(program),
    };
    let mut text = RUNTIME.to_owned();
    for function in &program.functions {
        text.push('\n');
        text.push_str(&declaration(function, &shared));
    }
    text.push_str("\n$.test([\n");
    for test in &program.tests {
        text.push_str(&entry(test, &shared));
    }
    text.push_str("]);\n");
    text
}

/// Functions start with `$`, so that no variable hides them.
fn function_names(program: &Program) -> UnorderedMap<ItemId, String> {
    let mut names = Names::default();
    for name in [HANDLERS, STOP, PAUSE] {
        names.unique(name);
    }
    let mut functions = UnorderedMap::default();
    for function in &program.functions {
        let name = names.unique(&format!("${}", function.name));
        functions.insert(function.id, name);
    }
    functions
}

fn declaration(function: &Function, shared: &Shared) -> String {
    let code = Code::new(&function.body, Some(function), shared);
    let parameters = code.parameters();
    let name = code.function(function.id);
    format!("function {name}({parameters}) {{\n{}}}\n", code.body(1))
}

fn entry(Test { module, name, body }: &Test, shared: &Shared) -> String {
    let name = values::string(&format!("{module}: {name}"));
    let code = Code::new(body, None, shared);
    let (parameters, code) = (code.parameters(), code.body(3));
    let effects = if body.effects.is_pure() {
        String::new()
    } else {
        format!("    effects: {},\n", shared.keys.argument(&body.effects))
    };
    format!(
        "  {{\n    name: {name},\n{effects}    run: ({parameters}) => {{\n{code}    }},\n  }},\n"
    )
}
