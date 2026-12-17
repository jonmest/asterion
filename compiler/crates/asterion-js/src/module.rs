//! Whole programs.

use asterion_core::{Body, Failure, Function, Program, Test, Ty};
use asterion_span::{ItemId, UnorderedMap};

use crate::code::statements::{Code, Shared};
use crate::effects::calls::HANDLERS;
use crate::effects::handlers::{PAUSE, STOP};
use crate::effects::hidden::HiddenParameters;
use crate::keys::Keys;
use crate::names::Names;
use crate::traits;
use crate::traits::{OWN, Scope, Signatures};
use crate::values;

const RUNTIME: &str = include_str!("runtime.js");

/// A JavaScript module that runs all tests of a program. It prints the result of each one, and ends
/// with an exit code other than zero if one of them fails.
#[must_use]
pub fn tests(program: &Program) -> String {
    let shared = shared(program);
    let mut text = declarations(program, &shared);
    text.push_str("\n$.test([\n");
    for test in &program.tests {
        text.push_str(&entry(test, &shared));
    }
    text.push_str("]);\n");
    text
}

/// A JavaScript module that runs `main`, and ends with the exit code of the program (PRG-05). `None`
/// if the program is a library.
#[must_use]
pub fn start(program: &Program) -> Option<String> {
    let mut functions = program.functions.iter();
    let start = program.main.as_ref()?;
    let main = functions.find(|function| function.id == start.function)?;
    let shared = shared(program);
    let name = shared.functions.get(&main.id)?;
    let handlers = system_handlers(&main.body, &start.failures, &shared);
    let declarations = declarations(program, &shared);
    Some(format!(
        "{declarations}\n$.start(($fail) => {name}({handlers}));\n"
    ))
}

/// The handlers for the effects of `main`, which the runtime provides.
fn system_handlers(main: &Body, failures: &[Failure], shared: &Shared) -> String {
    if main.effects.is_pure() {
        return String::new();
    }
    let handlers = main.effects.parts().filter_map(|effect| {
        let Ty::Effect { name, .. } = effect else {
            return None;
        };
        let key = shared.keys.text(effect);
        let failure = failures.iter().find(|failure| failure.effect == *effect);
        Some(if let Some(Failure { text, .. }) = failure {
            let text = shared.function_value(text, Scope::new(&[]));
            format!("{key}: $fail({text})")
        } else {
            format!("{key}: $.system.{name}")
        })
    });
    format!("{{ {} }}", handlers.collect::<Vec<_>>().join(", "))
}

fn shared(program: &Program) -> Shared {
    Shared {
        functions: function_names(program),
        keys: Keys::new(program),
        hidden: HiddenParameters::new(program),
        traits: traits::names(program),
        signatures: Signatures::new(program),
    }
}

/// The runtime, all functions, and all implementations.
fn declarations(program: &Program, shared: &Shared) -> String {
    let mut text = RUNTIME.to_owned();
    for function in &program.functions {
        text.push('\n');
        text.push_str(&declaration(function, shared));
    }
    for implementation in &program.implementations {
        text.push('\n');
        text.push_str(&shared.implementation(implementation));
    }
    text
}

/// Functions and implementations start with `$`, so that no variable hides them.
fn function_names(program: &Program) -> UnorderedMap<ItemId, String> {
    let mut names = Names::default();
    for name in [HANDLERS, STOP, PAUSE, OWN] {
        names.unique(name);
    }
    let mut functions = UnorderedMap::default();
    let all = program.functions.iter();
    let all = all.map(|function| (function.id, &function.name));
    let implementations = program.implementations.iter();
    let implementations = implementations.map(|all| (all.id, &all.name));
    for (id, name) in all.chain(implementations) {
        functions.insert(id, names.unique(&format!("${}", identifier(name))));
    }
    functions
}

/// `impl_Show_for_List_T_show` for `impl Show for List[T].show`, and `trait_Show_show` for
/// `Show.show`
fn identifier(name: &str) -> String {
    let parts = name.split(|character: char| !character.is_alphanumeric() && character != '_');
    let parts: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
    let name = parts.join("_");
    if name.starts_with(char::is_uppercase) {
        // `$Show_show` could also be the hidden parameter for a type parameter `Show_show`.
        return format!("trait_{name}");
    }
    name
}

fn declaration(function: &Function, shared: &Shared) -> String {
    let code = Code::new(&function.body, Some(function), shared);
    let parameters = code.parameters();
    let name = shared.functions.get(&function.id);
    let name = name.map_or("", String::as_str);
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
