//! The raw operations that change an array in place, translated for both machines.

use asterion_abi::Machine;
use asterion_mir::{
    Block, Class, Convention, Function, Holds, Local, LocalId, Program, Statement, Taken, Value,
};

fn local(name: &str, class: Class) -> Local {
    Local {
        name: name.to_owned(),
        class,
        site: None,
        holds: Holds::Value,
    }
}

/// One function that uses all four raw changes.
fn tried() -> Function {
    let ids: Vec<LocalId> = (0..18).map(LocalId).collect();
    let mut locals = vec![
        local("array", Class::Object),
        local("item", Class::Object),
        local("kind", Class::Number),
        local("position", Class::Number),
        local("first", Class::Number),
        local("second", Class::Number),
    ];
    locals.extend((6..18).map(|_| local("status", Class::Number)));
    // The results of the four changes hold arrays.
    for at in [7, 9, 11, 13] {
        locals[at] = local("result", Class::Object);
    }
    let body = vec![
        Statement::Let(ids[2], Value::Number(0)),
        Statement::Let(ids[3], Value::Number(0)),
        Statement::Let(ids[4], Value::Number(1)),
        Statement::Let(ids[5], Value::Number(2)),
        Statement::TryPush {
            changed: ids[6],
            result: ids[7],
            array: ids[0],
            first: ids[1],
            second: None,
            objects: Some(ids[2]),
        },
        Statement::TryPush {
            changed: ids[8],
            result: ids[9],
            array: ids[0],
            first: ids[4],
            second: Some(ids[5]),
            objects: None,
        },
        Statement::TrySet {
            changed: ids[10],
            result: ids[11],
            array: ids[0],
            position: ids[3],
            first: ids[1],
            second: None,
        },
        Statement::TrySet {
            changed: ids[12],
            result: ids[13],
            array: ids[0],
            position: ids[3],
            first: ids[4],
            second: Some(ids[5]),
        },
        Statement::Return(ids[13]),
    ];
    Function {
        name: "tried".to_owned(),
        convention: Convention::Code,
        parameters: vec![ids[0], ids[1]],
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals,
        body: Block(body),
    }
}

// [EXP-07]
#[test]
fn the_raw_array_changes_translate_for_both_machines() {
    let program = Program {
        functions: vec![tried()],
        ..Program::default()
    };
    for machine in [Machine::X64, Machine::Arm64] {
        let text = asterion_codegen_native::clif(&program, machine).unwrap();
        assert!(text.contains("tried"), "{text}");
    }
}
