//! What the compiler knows of the operations and types of the library that the runtime library has code for.

use asterion_compile::{Library, Origin, Source};
use asterion_core::TypeDeclaration;
use asterion_span::UnorderedSet;

// [WS-16]
#[test]
fn every_operation_that_the_runtime_library_does_is_in_the_library() {
    let library = Library::new();
    for (effect, operation) in asterion_mir_lower::system_operations() {
        let name = format!("{}.{operation}", effect.name);
        assert!(library.has(effect.module, &name), "there is no `{name}`");
    }
}

/// An array shares its free room, but not for something that is closed when nobody has it any more. So the compiler has
/// to know each type whose values the runtime library makes as an object of its own (decision 0121). The list has them
/// all, because the runtime library makes such an object only from a line of it.
// [EXP-07], [PRG-13]
#[test]
fn the_compiler_knows_of_everything_that_the_runtime_library_closes() {
    let main = "import std/async (Task)
fn main() {}
";
    let source = Source {
        path: "main.ast".to_owned(),
        module: "main".to_owned(),
        text: main.to_owned(),
        origin: Origin::Source,
    };
    let compiled = asterion_compile::compile(&Library::new(), [source]);
    let program = compiled.program.as_ref().unwrap();
    let types = &program.declared.types;
    let mut standard = UnorderedSet::default();
    for ty in types {
        if compiled.is_library(ty.id.file) {
            standard.insert(ty.id.file);
        }
    }
    let closing = asterion_mir_lower::closing_types(program, &standard).unwrap();
    for native in asterion_mir_lower::native_types() {
        let module = format!("std/{}", native.module);
        let is_it = |ty: &&TypeDeclaration| {
            ty.name == native.name && compiled.library_module(ty.id.file) == Some(&module)
        };
        let ty = types.iter().find(is_it);
        let ty = ty.unwrap_or_else(|| panic!("the library has no {native:?}"));
        assert!(
            closing.contains(&ty.id),
            "the compiler does not know that something in {native:?} is closed"
        );
    }
}
