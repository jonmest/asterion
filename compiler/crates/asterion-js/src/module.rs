//! Whole programs.

use std::cell::RefCell;

use asterion_core::{Body, Failure, Function, Program, Test, Ty};
use asterion_span::{ItemId, UnorderedMap};

use crate::code::statements::{Code, Shared};
use crate::constants::Constants;
use crate::effects::calls::HANDLERS;
use crate::effects::handlers::{PAUSE, STOP};
use crate::effects::hidden::HiddenParameters;
use crate::effects::waiting::{Waiting, WaitingPlan};
use crate::foreign;
use crate::keys::Keys;
use crate::marks::Marks;
use crate::names::Names;
use crate::runtime;
use crate::traits;
use crate::traits::{OWN, Scope, Signatures};
use crate::values;

/// A JavaScript module that runs all tests of a program. It prints the result of each one, and ends
/// with an exit code other than zero if one of them fails. `folders` says where the files of foreign
/// code are: one folder for each package, in the order of the packages, each ending with `/`.
#[must_use]
pub fn tests(program: &Program, folders: &[String]) -> String {
    let shared = shared(program);
    let Declarations { imports, mut code } = declarations(program, &shared, folders);
    let mut entries = String::new();
    for test in &program.tests {
        entries.push_str(&entry(test, &shared));
    }
    code.push_str(&shared.constants.borrow().declarations());
    code.push_str("\n$.test([\n");
    code.push_str(&entries);
    code.push_str("], ");
    code.push_str(&values(program, &shared));
    code.push_str(");\n");
    whole(&imports, &code, &shared)
}

/// The imports of foreign code, the parts of the runtime that they and `code` use, and `code`
/// (PKG-23). The imports also hold the functions that call foreign code. The marks of the calls in
/// `code` become a table, which comes before it.
fn whole(imports: &str, code: &str, shared: &Shared) -> String {
    let marked = shared.marks.take_out(code);
    let code = &marked.code;
    // The runtime has the same parts wherever the code starts.
    let runtime = runtime::for_code(&format!("{imports}{}{code}", marked.table(0)));
    let lines = imports.lines().count() + runtime.lines().count();
    let table = marked.table(lines + 2);
    format!("{imports}{runtime}{table}{code}")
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
    let Declarations { imports, code } = declarations(program, &shared, folders);
    let values = values(program, &shared);
    let runner = if shared.waiting.is_generator(main.id, &waiting) {
        "startWaiting"
    } else {
        "start"
    };
    let constants = shared.constants.borrow().declarations();
    let code = format!("{code}{constants}\n$.{runner}(($fail) => {name}({handlers}), {values});\n");
    Some(whole(&imports, &code, &shared))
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
        } else if waiting_effects.contains(id) && !matches!(name.as_str(), "Http" | "Browser") {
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
        known: program.known.clone(),
        marks: Marks::default(),
        constants: RefCell::new(Constants::default()),
    }
}

/// The imports of foreign code, and the code of the program that comes after the runtime.
struct Declarations {
    imports: String,
    code: String,
}

/// The imports of foreign code, all functions, and all implementations.
fn declarations(program: &Program, shared: &Shared, folders: &[String]) -> Declarations {
    let mut imports = String::new();
    for function in &program.foreign {
        let folder = folders.get(function.package).or(folders.first());
        let folder = folder.map_or("./", String::as_str);
        imports.push_str(&foreign::import(function, shared, folder));
    }
    let mut text = String::new();
    for function in &program.foreign {
        text.push_str(&foreign::mark(function, shared));
    }
    for function in &program.functions {
        for waiting in shared.waiting.function_versions(function.id) {
            text.push('\n');
            text.push_str(&declaration(function, waiting, shared));
        }
        if let Some(sign) = sign_of(program, function.id) {
            let name = shared.functions.get(&function.id);
            let name = name.map_or("", String::as_str);
            text.extend([name, ".sign = ", sign, ";\n"]);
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
    Declarations {
        imports,
        code: text,
    }
}

/// For `compare` of whole numbers and texts, a function that gives the order as a number, which the
/// runtime calls where it compares many values (decision 0079).
fn sign_of(program: &Program, function: ItemId) -> Option<&'static str> {
    let mut orders = program.known.orders.iter();
    let found = orders.find(|known| known.compare == function)?;
    match found.ty {
        Ty::Integer(_) | Ty::Bool => {
            Some("(self, other) => (self < other ? -1 : self > other ? 1 : 0)")
        }
        Ty::Char | Ty::String => Some("$.compareText"),
        // `NaN` has a place in the order, which `<` does not know.
        Ty::Float(_) => Some("$.compareFloats"),
        Ty::Unit
        | Ty::Never
        | Ty::Parameter(_)
        | Ty::Named { .. }
        | Ty::Array(_)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Function { .. }
        | Ty::Row(_)
        | Ty::Effect { .. } => None,
    }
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

/// For each failure that can end a test, the function that writes it as text, or the text for a type
/// that no function writes (MOD-23).
fn failures_of(body: &Body, failures: &[Failure], shared: &Shared) -> String {
    let all = body.effects.parts().filter_map(|effect| {
        let Ty::Effect { arguments, .. } = effect else {
            return None;
        };
        let key = shared.keys.text(effect);
        let failure = failures.iter().find(|failure| failure.effect == *effect);
        Some(if let Some(Failure { text, .. }) = failure {
            let text = shared.function_value(text, Scope::new(&[]), &Waiting::default());
            format!("{key}: {text}")
        } else {
            let error = arguments.first().map(Ty::to_string).unwrap_or_default();
            let text = format!("a value of `{error}`, which does not implement `Debug`");
            format!("{key}: () => {}", values::string(&text))
        })
    });
    format!("{{ {} }}", all.collect::<Vec<_>>().join(", "))
}

fn entry(test: &Test, shared: &Shared) -> String {
    let Test {
        module,
        name,
        body,
        failures,
    } = test;
    let name = values::string(&format!("{module}: {name}"));
    let code = Code::new(body, None, &Waiting::default(), shared);
    let (parameters, code) = (code.parameters(), code.body(3));
    let written = if body.effects.is_pure() {
        String::new()
    } else {
        format!("    failures: {},\n", failures_of(body, failures, shared))
    };
    format!(
        "  {{\n    name: {name},\n{written}    run: ({parameters}) => {{\n{code}    }},\n  }},\n"
    )
}
