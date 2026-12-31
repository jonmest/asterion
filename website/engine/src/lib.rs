//! The compiler, for the tour of the website: a page gives it a program, and gets JavaScript or the
//! messages of the compiler.
//!
//! The page and this module share only memory. The page asks for room with [`room`], writes the
//! program there as a JSON object with the path and the text of each file, and calls [`compile`].
//! The answer is JSON, whose place and length [`answer`] and [`answer_length`] say.

use std::cell::RefCell;
use std::collections::BTreeMap;

use asterion_compile::{
    Compilation, Library, Origin, Package, PackageTarget, PackageTargets, Source, compile_packages,
    module_of_path,
};
use asterion_diag::Severity;
use asterion_render::{Color, Sources, to_json, to_terminal};
use serde_json::{Value, json};

thread_local! {
    static LIBRARY: Library = Library::for_few();
    static PROGRAM: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ANSWER: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Makes room for a program of `length` bytes, and says where it is.
#[unsafe(no_mangle)]
pub extern "C" fn room(length: usize) -> *mut u8 {
    PROGRAM.with_borrow_mut(|program| {
        program.clear();
        program.resize(length, 0);
        program.as_mut_ptr()
    })
}

/// Compiles the program that the page wrote. With `tests` other than zero, the JavaScript runs its
/// tests, and otherwise its `main`.
#[unsafe(no_mangle)]
pub extern "C" fn compile(tests: u32) {
    let text = PROGRAM.with_borrow(|program| String::from_utf8_lossy(program).into_owned());
    let answer = match serde_json::from_str(&text) {
        Ok(files) => LIBRARY.with(|library| compiled(library, files, tests != 0)),
        Err(error) => json!({ "problem": error.to_string() }),
    };
    ANSWER.set(answer.to_string());
}

/// Where the answer is.
#[unsafe(no_mangle)]
pub extern "C" fn answer() -> *const u8 {
    ANSWER.with_borrow(|answer| answer.as_ptr())
}

/// How many bytes the answer has.
#[unsafe(no_mangle)]
pub extern "C" fn answer_length() -> usize {
    ANSWER.with_borrow(String::len)
}

fn compiled(library: &Library, files: BTreeMap<String, String>, tests: bool) -> Value {
    let files_count = files.len();
    let sources = files.into_iter().map(|(path, text)| Source {
        module: module_of_path(&path),
        path,
        text,
        origin: Origin::default(),
    });
    // Several files are several programs, such as a server and its client, of which the page runs only
    // what a browser can do. Without a target, the compiler checks the types of the rest as well.
    let targets = if files_count > 1 {
        vec![]
    } else {
        vec![PackageTarget::Browser]
    };
    let package = Package {
        targets: PackageTargets {
            targets,
            ..PackageTargets::default()
        },
        sources: sources.collect(),
        ..Package::default()
    };
    let compilation = compile_packages(library, vec![package]);
    let messages = messages(&compilation);
    let folders = ["./".to_owned()];
    let effects = compilation.effects;
    let code = compilation.program.and_then(|program| {
        if tests {
            Some(asterion_js::tests(&program.for_tests(), &folders))
        } else {
            asterion_js::start(&program.for_main(), &folders)
        }
    });
    json!({ "code": code, "effects": effects, "messages": messages })
}

/// The messages of the compiler, as text and with their places.
fn messages(compilation: &Compilation) -> Vec<Value> {
    let sources = Sources {
        files: &compilation.files,
        find_node: &|anchor| compilation.find(anchor),
    };
    let messages = compilation.diagnostics.iter().map(|diagnostic| {
        let mut text = String::new();
        // Writing into a `String` does not fail.
        let _ = to_terminal(&mut text, diagnostic, &sources, Color::Plain);
        json!({
            "is_error": diagnostic.severity() != Severity::Warning,
            "text": text,
            "details": to_json(diagnostic, &sources),
        })
    });
    messages.collect()
}
