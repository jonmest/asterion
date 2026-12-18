//! Whole programs.

use asterion_core::{Body, Failure, FieldShape, Foreign, Function, Program, Shape, Test, Ty};
use asterion_span::{ItemId, UnorderedMap};

use crate::code::statements::{Code, Shared};
use crate::effects::calls::HANDLERS;
use crate::effects::handlers::{PAUSE, STOP};
use crate::effects::hidden::HiddenParameters;
use crate::effects::waiting::{Waiting, WaitingPlan};
use crate::keys::Keys;
use crate::names::Names;
use crate::traits;
use crate::traits::{OWN, Scope, Signatures};
use crate::values;

const RUNTIME: &str = include_str!("runtime.js");

/// The JavaScript that every program gets from the compiler.
#[must_use]
pub fn runtime() -> &'static str {
    RUNTIME
}

/// A JavaScript module that runs all tests of a program. It prints the result of each one, and ends
/// with an exit code other than zero if one of them fails. `folders` says where the files of foreign
/// code are: one folder for each package, in the order of the packages, each ending with `/`.
#[must_use]
pub fn tests(program: &Program, folders: &[String]) -> String {
    let shared = shared(program);
    let mut text = declarations(program, &shared, folders);
    text.push_str("\n$.test([\n");
    for test in &program.tests {
        text.push_str(&entry(test, &shared));
    }
    text.push_str("], ");
    text.push_str(&values(program, &shared));
    text.push_str(");\n");
    text
}

/// A JavaScript module that runs `main`, and ends with the exit code of the program (PRG-05). `None`
/// if the program is a library. `folders` says where the files of foreign code are: one folder for
/// each package, in the order of the packages, each ending with `/`.
#[must_use]
pub fn start(program: &Program, folders: &[String]) -> Option<String> {
    let mut functions = program.functions.iter();
    let start = program.main.as_ref()?;
    let main = functions.find(|function| function.id == start.function)?;
    let shared = shared(program);
    let waiting = shared.waiting.main_waiting(main.id);
    let name = shared
        .waiting
        .function_name(&shared.functions, main.id, &waiting);
    let handlers = system_handlers(
        &main.body,
        &start.failures,
        &shared,
        &program.waiting_effects,
    );
    let declarations = declarations(program, &shared, folders);
    let values = values(program, &shared);
    let runner = if shared.waiting.is_generator(main.id, &waiting) {
        "startWaiting"
    } else {
        "start"
    };
    Some(format!(
        "{declarations}\n$.{runner}(($fail) => {name}({handlers}), {values});\n"
    ))
}

/// The handlers for the effects of `main`, which the runtime provides.
fn system_handlers(
    main: &Body,
    failures: &[Failure],
    shared: &Shared,
    waiting_effects: &[ItemId],
) -> String {
    if main.effects.is_pure() {
        return String::new();
    }
    let handlers = main.effects.parts().filter_map(|effect| {
        let Ty::Effect { id, name, .. } = effect else {
            return None;
        };
        let key = shared.keys.text(effect);
        let failure = failures.iter().find(|failure| failure.effect == *effect);
        Some(if let Some(Failure { text, .. }) = failure {
            let text = shared.function_value(text, Scope::new(&[]), &Waiting::default());
            format!("{key}: $fail({text})")
        } else if waiting_effects.contains(id) && name != "Http" && name != "Net" {
            format!("{key}: $.systemWaiting.{name}")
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
        waiting: WaitingPlan::new(program),
    }
}

/// The runtime, all functions, and all implementations.
fn declarations(program: &Program, shared: &Shared, folders: &[String]) -> String {
    let mut text = String::new();
    for function in &program.foreign {
        let folder = folders.get(function.package).or(folders.first());
        let folder = folder.map_or("./", String::as_str);
        text.push_str(&foreign(function, shared, folder));
    }
    text.push_str(RUNTIME);
    for function in &program.functions {
        for waiting in shared.waiting.function_versions(function.id) {
            text.push('\n');
            text.push_str(&declaration(function, waiting, shared));
        }
    }
    for implementation in &program.implementations {
        text.push('\n');
        text.push_str(&shared.implementation(implementation));
    }
    for value in &program.values {
        text.push_str("\nlet ");
        text.push_str(&shared.value(*value));
        text.push_str(";\n");
    }
    text
}

/// A function that calculates the values outside of functions, in their order. The runtime calls
/// it before `main` or the tests, so that it can report a panic (PRG-04, PRG-05).
fn values(program: &Program, shared: &Shared) -> String {
    let values = program.values.iter();
    let values: String = values.map(|value| value_of(*value, shared)).collect();
    format!("() => {{\n{values}}}")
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
    let foreign = program.foreign.iter();
    let all = all.chain(foreign.map(|function| (function.id, &function.name)));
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

/// Calculates a value outside of functions, and keeps the result.
fn value_of(value: ItemId, shared: &Shared) -> String {
    let function = shared.functions.get(&value);
    let function = function.map_or("", String::as_str);
    format!("  {} = {function}();\n", shared.value(value))
}

fn declaration(function: &Function, waiting: &Waiting, shared: &Shared) -> String {
    let code = Code::new(&function.body, Some(function), waiting, shared);
    let parameters = code.parameters();
    let name = shared
        .waiting
        .function_name(&shared.functions, function.id, waiting);
    let body = code.body(1);
    if code.mode().is_waiting() {
        format!("function* {name}({parameters}) {{\n{body}}}\n$.waiting({name});\n")
    } else {
        format!("function {name}({parameters}) {{\n{body}}}\n")
    }
}

/// Imports a function of foreign code. The function around it keeps the handlers of the program and
/// the result to itself, because the foreign function has neither.
fn foreign(function: &Foreign, shared: &Shared, folder: &str) -> String {
    let name = shared.functions.get(&function.id);
    let name = name.map_or("", String::as_str);
    let imported = &function.name;
    let file = values::string(&format!("{folder}{}", function.file));
    let text = values::string(imported);
    let names = (0..function.parameters.len()).map(|position| format!("_{position}"));
    let parameters = names.clone().collect::<Vec<_>>().join(", ");
    let passed = names
        .zip(&function.parameters)
        .map(|(name, called_with)| match called_with {
            Some(called_with) => callback(&text, &name, called_with),
            None => name,
        });
    let call = format!("{name}$js({})", passed.collect::<Vec<_>>().join(", "));
    // What foreign code returns is checked before the program uses it (FFI-23).
    let body = if function.result == Shape::Unit {
        format!("{call}; $.back();")
    } else {
        let check = check(&function.result);
        format!("return $.from_foreign({text}, {check}, {call});")
    };
    format!(
        "import {{ {imported} as {name}$js }} from {file};\n\
         function {name}({parameters}) {{ {body} }}\n",
        imported = function.name
    )
}

/// A function that is passed to foreign code. What the foreign code calls it with is checked first,
/// except for values that it can only pass on. The runtime takes care of a panic in it.
fn callback(foreign: &str, name: &str, called_with: &[Shape]) -> String {
    if called_with.iter().all(|shape| *shape == Shape::Unchecked) {
        return format!("$.called({name})");
    }
    let names = (0..called_with.len()).map(|position| format!("${position}"));
    let parameters = names.clone().collect::<Vec<_>>().join(", ");
    let checked = names.zip(called_with).map(|(name, shape)| {
        if *shape == Shape::Unchecked {
            return name;
        }
        format!("$.from_foreign({foreign}, {}, {name}, true)", check(shape))
    });
    let checked = checked.collect::<Vec<_>>().join(", ");
    format!("$.called(({parameters}) => {name}({checked}))")
}

/// The function of the runtime that checks a value from foreign code.
fn check(shape: &Shape) -> String {
    match shape {
        Shape::Unit => "$.foreign.unit".to_owned(),
        Shape::Bool => "$.foreign.bool".to_owned(),
        Shape::Integer(ty) => format!("$.foreign.{}", ty.name()),
        Shape::Float(ty) => format!("$.foreign.{}", ty.name()),
        Shape::Char => "$.foreign.char".to_owned(),
        Shape::String => "$.foreign.string".to_owned(),
        Shape::Array(element) => format!("$.foreign.array({})", check(element)),
        Shape::Record(fields) => {
            let fields = fields.iter().map(|FieldShape { name, shape }| {
                format!("[{}, {}]", values::string(name), check(shape))
            });
            format!(
                "$.foreign.record([{}])",
                fields.collect::<Vec<_>>().join(", ")
            )
        }
        Shape::Unchecked => "$.foreign.any".to_owned(),
    }
}

fn entry(Test { module, name, body }: &Test, shared: &Shared) -> String {
    let name = values::string(&format!("{module}: {name}"));
    let code = Code::new(body, None, &Waiting::default(), shared);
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
