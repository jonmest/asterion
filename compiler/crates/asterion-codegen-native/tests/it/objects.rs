//! New objects: the size of an array literal, and the masks of its fields.

use asterion_abi::Machine;
use asterion_mir::{
    Block, Class, Convention, Function, Holds, Local, LocalId, Program, Statement, Taken, Value,
};

const MACHINES: [Machine; 2] = [Machine::X64, Machine::Arm64];

fn local(name: &str, class: Class) -> Local {
    Local {
        name: name.to_owned(),
        class,
        site: None,
        holds: Holds::Value,
    }
}

fn program(locals: Vec<Local>, parameters: Vec<LocalId>, body: Vec<Statement>) -> Program {
    let function = Function {
        name: "objects".to_owned(),
        convention: Convention::Code,
        parameters,
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals,
        body: Block(body),
    };
    Program {
        functions: vec![function],
        ..Program::default()
    }
}

// [TYP-60]
#[test]
fn an_array_literal_has_the_bytes_that_its_header_and_elements_take() {
    for (length, bytes) in [(0_u32, 32_u64), (3, 56), (8, 96)] {
        let arrangement = LocalId(0);
        let array = LocalId(1);
        let items: Vec<LocalId> = (0..length).map(|at| LocalId(2 + at)).collect();
        let mut locals = vec![
            local("arrangement", Class::Object),
            local("array", Class::Object),
        ];
        locals.extend((0..length).map(|at| local(&format!("item{at}"), Class::Number)));
        let mut body = Vec::new();
        for item in &items {
            body.push(Statement::Let(*item, Value::Number(1)));
        }
        body.push(Statement::Let(array, Value::Array(items)));
        body.push(Statement::Return(array));
        let program = program(locals, vec![arrangement], body);
        for machine in MACHINES {
            let text = asterion_codegen_native::clif(&program, machine).unwrap();
            let wanted = format!("iconst.i64 {bytes}");
            assert!(text.contains(&wanted), "{length}: {text}");
        }
    }
}

/// The classes of five fields, and the local that says what an unknown one is.
fn five_fields(unknown: bool) -> (Vec<LocalId>, Vec<Local>, Vec<Statement>) {
    let fields: Vec<LocalId> = (0..5).map(LocalId).collect();
    let types = LocalId(6);
    let class = |at: i64| match at {
        0 => Class::Object,
        4 if unknown => Class::Unknown { types, bit: 1 },
        _ => Class::Number,
    };
    let mut locals: Vec<Local> = (0..5)
        .map(|at| local(&format!("field{at}"), class(i64::from(at))))
        .collect();
    locals.push(local("object", Class::Object));
    locals.push(local("types", Class::Number));
    let mut body = vec![Statement::Let(types, Value::Number(0))];
    for (at, field) in fields.iter().copied().enumerate() {
        let at = u64::try_from(at).unwrap_or(0);
        let value = match at {
            0 => Value::Array(vec![]),
            4 if unknown => Value::Copy(types),
            _ => Value::Number(at),
        };
        body.push(Statement::Let(field, value));
    }
    (fields, locals, body)
}

// [ARC-18]
#[test]
fn known_field_classes_make_their_mask_without_instructions() {
    let (fields, locals, mut body) = five_fields(false);
    body.push(Statement::Let(LocalId(5), Value::New { tag: 0, fields }));
    body.push(Statement::Return(LocalId(5)));
    let program = program(locals, vec![], body);
    for machine in MACHINES {
        let text = asterion_codegen_native::clif(&program, machine).unwrap();
        let (code, _) = text.split_once("; instructions").unwrap_or((&text, ""));
        assert_eq!(code.matches("ushr ").count(), 0, "{text}");
        assert_eq!(code.matches("band ").count(), 0, "{text}");
    }
}

// [ARC-18]
#[test]
fn only_unknown_field_classes_test_the_type_word_in_their_mask() {
    let (fields, locals, mut body) = five_fields(true);
    body.remove(0);
    body.push(Statement::Let(LocalId(5), Value::New { tag: 0, fields }));
    body.push(Statement::Return(LocalId(5)));
    let program = program(locals, vec![LocalId(6)], body);
    for machine in MACHINES {
        let text = asterion_codegen_native::clif(&program, machine).unwrap();
        let (code, _) = text.split_once("; instructions").unwrap_or((&text, ""));
        assert_eq!(code.matches("ushr ").count(), 1, "{text}");
        assert_eq!(code.matches("band ").count(), 1, "{text}");
    }
}

// [EFF-32], [ARC-19]
#[test]
fn a_field_gets_a_shared_value_only_after_the_value_is_marked_shared() {
    let cell = LocalId(0);
    let value = LocalId(1);
    let locals = vec![
        Local {
            name: "cell".to_owned(),
            class: Class::Object,
            site: None,
            holds: Holds::Cell,
        },
        local("value", Class::Object),
    ];
    let body = vec![
        Statement::SetField {
            object: cell,
            field: 0,
            value,
        },
        Statement::Return(cell),
    ];
    let program = program(locals, vec![cell, value], body);
    for machine in MACHINES {
        let text = asterion_codegen_native::clif(&program, machine).unwrap();
        let (code, _) = text.split_once("; instructions").unwrap_or((&text, ""));
        let share = code.find("call_indirect").unwrap_or(usize::MAX);
        let store = code.find("store notrap aligned v1").unwrap_or(usize::MAX);
        assert!(share < store, "{text}");
    }
}
