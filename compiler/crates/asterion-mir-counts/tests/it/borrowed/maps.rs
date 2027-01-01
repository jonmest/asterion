//! What a map gives belongs to it, so it needs a count of its own only if it outlives its place there.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Statement, Value};

use crate::mir;

/// Reads the value at a place of a map that the function has into local 3, does what `then` says, and gives a number back.
/// Parameter 0 is a new value for the map, parameter 1 a place, and parameter 2 a number.
fn read_from_map(then: Vec<Statement>) -> String {
    let runtime = |function, arguments: &[u32]| {
        let arguments = arguments.iter().map(|local| mir::l(*local));
        Value::Runtime(function, arguments.collect())
    };
    let mut body = vec![
        mir::define(4, runtime(RuntimeFunction::MapCollect, &[0, 0, 2, 2])),
        mir::define(3, runtime(RuntimeFunction::MapValue, &[4, 1, 2])),
    ];
    for statement in then {
        body.push(statement);
    }
    body.push(mir::define(5, Value::Length(mir::l(3))));
    body.push(mir::ret(5));
    let locals = "new* place number value* map* length changed*";
    let function = mir::function("main", 3, locals, body);
    mir::counted(mir::program(vec![function]), 0)
}

// [ARC-14], [TYP-91]
#[test]
fn a_value_that_is_only_looked_at_needs_no_count() {
    let text = read_from_map(vec![]);
    assert!(!text.contains("dup"), "{text}");
    let [read, gone] = ["length l3", "drop l4"].map(|what| text.find(what));
    assert!(read.is_some() && read < gone, "{text}");
}

// [ARC-14], [ARC-19], [TYP-91]
#[test]
fn a_value_has_a_count_before_its_map_changes() {
    for changed in [RuntimeFunction::MapPutOwned, RuntimeFunction::MapTake] {
        let arguments: &[u32] = if changed == RuntimeFunction::MapTake {
            &[4, 1, 2]
        } else {
            &[4, 1, 0, 0, 2]
        };
        let arguments = arguments.iter().map(|local| mir::l(*local)).collect();
        let text = read_from_map(vec![mir::define(6, Value::Runtime(changed, arguments))]);
        let [own, change] = ["dup l3", changed.name()].map(|what| text.find(what));
        assert!(own.is_some() && own < change, "{text}");
    }
}
