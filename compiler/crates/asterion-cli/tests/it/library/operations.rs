//! The operations of the library that the compiler knows by their names.

use asterion_compile::Library;

// [WS-16]
#[test]
fn every_operation_that_the_runtime_library_does_is_in_the_library() {
    let library = Library::new();
    for (effect, operation) in asterion_mir_lower::system_operations() {
        let name = format!("{}.{operation}", effect.name);
        assert!(library.has(effect.module, &name), "there is no `{name}`");
    }
}
