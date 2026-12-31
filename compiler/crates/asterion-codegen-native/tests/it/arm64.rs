//! The image of a program for arm64: where its parts are, and that every reference in its code
//! goes to the start of something. No processor is needed to run it.

use asterion_abi::{Header, Machine, RuntimeFunction};
use asterion_mir::{Block, Class, Convention, Function, FunctionId, GlobalId, Local, LocalId};
use asterion_mir::{Holds, Taken};
use asterion_mir::{Program, Statement, Static, StaticId, Value};
use asterion_span::Cores;

/// The largest page of memory of a kernel for arm64.
const PAGE: u64 = 65536;

/// A function that calls the function `callee`, and uses a static text, a value outside of
/// functions, the address of a function, and the runtime library.
fn uses_everything(callee: u32) -> Function {
    let number = |name: &str| Local {
        name: name.to_owned(),
        class: Class::Number,
        site: None,
        holds: Holds::Value,
    };
    let values = vec![
        Value::Call(FunctionId(callee), Vec::new(), Taken::NOTHING),
        Value::Static(StaticId(1)),
        Value::Global(GlobalId(1)),
        Value::Closure(FunctionId(callee), Vec::new()),
        Value::Runtime(RuntimeFunction::Retain, vec![LocalId(1)]),
    ];
    let names = ["called", "text", "global", "closure", "retained"];
    let mut body: Vec<Statement> = (0..)
        .map(LocalId)
        .zip(values)
        .map(|(local, value)| Statement::Let(local, value))
        .collect();
    body.push(Statement::Return(LocalId(0)));
    Function {
        name: "uses_everything".to_owned(),
        convention: Convention::Code,
        parameters: Vec::new(),
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: names.map(number).into(),
        body: Block(body),
    }
}

/// Where a `bl` or `b` at `at` goes.
fn call_target(at: u64, instruction: u32) -> Option<u64> {
    let distance = (instruction << 6).cast_signed() >> 4;
    (instruction >> 26 == 0b10_0101).then(|| at.wrapping_add_signed(i64::from(distance)))
}

/// The address that an `adrp` at `at` and the `add` after it make.
fn address(at: u64, adrp: u32, add: u32) -> Option<u64> {
    if adrp & 0x9f00_0000 != 0x9000_0000 {
        return None;
    }
    let steps = (adrp >> 5 & 0x7_ffff) << 2 | adrp >> 29 & 3;
    let steps = (steps << 11).cast_signed() >> 11;
    assert_eq!(add & 0xffc0_0000, 0x9100_0000, "no `add` at {at:#x}");
    let start = (at & !0xfff).wrapping_add_signed(i64::from(steps) * 0x1000);
    Some(start + u64::from(add >> 10 & 0xfff))
}

// [ARC-18]
#[test]
fn every_reference_in_the_code_goes_to_the_start_of_something() {
    let functions: Vec<Function> = (0..300)
        .map(|callee| uses_everything(299 - callee))
        .collect();
    let text = |text: &str| Static::Text(text.to_owned());
    let program = Program {
        functions,
        statics: vec![text("a longer text of more than a word"), text("used")],
        globals: 2,
        ..Program::default()
    };
    let image = asterion_codegen_native::compile(&program, Machine::Arm64, Cores::ONE).unwrap();
    let header = Header::read(&image).unwrap();
    assert_eq!(header.code, PAGE);
    assert!(header.code_size > 0x4000, "the code spans steps of `adrp`");
    assert_eq!(header.data % PAGE, 0);
    assert_eq!(u64::try_from(image.len()).unwrap() % PAGE, 0);
    assert_eq!(
        header.fixup_count, 0,
        "the code needs no change when it is loaded"
    );

    let start = usize::try_from(header.code).unwrap();
    let size = usize::try_from(header.code_size).unwrap();
    let code: Vec<(u64, u32)> = (header.code..)
        .step_by(4)
        .zip(image[start..start + size].chunks_exact(4))
        .map(|(at, bytes)| (at, u32::from_le_bytes(bytes.try_into().unwrap())))
        .collect();
    let calls: Vec<u64> = code
        .iter()
        .filter_map(|(at, instruction)| call_target(*at, *instruction))
        .collect();
    assert_eq!(calls.len(), 300);
    let mut functions = calls.clone();
    functions.sort_unstable();
    functions.dedup();
    assert_eq!(functions.len(), 300, "each function is called once");
    assert_eq!(functions.first(), Some(&header.code));

    // The first static object has a count, a shape, a length, and 5 words of text.
    let used = header.statics + 8 * 8;
    let addresses: Vec<u64> = code
        .windows(2)
        .filter_map(|pair| address(pair[0].0, pair[0].1, pair[1].1))
        .collect();
    assert!(addresses.contains(&used));
    assert!(addresses.contains(&header.table));
    for place in addresses {
        let globals = header.table + 8 * header.table_size;
        let known = place == used || place == header.table || place == globals;
        assert!(known || functions.contains(&place), "{place:#x}");
    }
}
