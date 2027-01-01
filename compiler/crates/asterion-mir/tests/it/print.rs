//! The printed form of MIR, whose numbers of statements the messages of the check use.

use asterion_abi::RuntimeFunction;
use asterion_mir::Holds;
use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, LabelId, Local, LocalId, Program, Statement,
    Static, StaticId, Value,
};

/// A function with each kind of statement, and blocks inside of blocks.
fn everything() -> Function {
    let l = LocalId;
    let local = |name: &str, class| Local {
        name: name.to_owned(),
        class,
        site: None,
        holds: Holds::Value,
    };
    let body = vec![
        Statement::Let(l(1), Value::Static(StaticId(0))),
        Statement::Declare(l(2)),
        Statement::Loop(
            LabelId(1),
            Block(vec![Statement::If {
                condition: l(0),
                then: Block(vec![Statement::Break(LabelId(1))]),
                otherwise: Block(vec![Statement::Continue(LabelId(1))]),
            }]),
        ),
        Statement::Switch {
            value: l(0),
            cases: vec![
                Block(vec![Statement::Set(l(2), l(1))]),
                Block(vec![Statement::Panic(l(1), None)]),
            ],
        },
        Statement::Labeled(LabelId(2), Block(vec![Statement::Dup(l(2))])),
        Statement::Let(
            l(3),
            Value::Runtime(RuntimeFunction::TextJoin, vec![l(1), l(2)]),
        ),
        Statement::TrySet {
            changed: l(0),
            result: l(2),
            array: l(1),
            position: l(0),
            first: l(1),
            second: Some(l(0)),
        },
        Statement::TryPush {
            changed: l(0),
            result: l(2),
            array: l(1),
            first: l(1),
            second: None,
            objects: Some(l(0)),
        },
        Statement::Drop(l(2)),
        Statement::Return(l(3)),
    ];
    Function {
        name: "everything".to_owned(),
        convention: Convention::Code,
        parameters: vec![l(0)],
        taken: asterion_mir::Taken::NOTHING,
        further: Vec::new(),
        locals: vec![
            local("flag", Class::Number),
            local("s", Class::Object),
            local("chosen", Class::Object),
            local(
                "t",
                Class::Unknown {
                    types: l(0),
                    bit: 1,
                },
            ),
        ],
        body: Block(body),
    }
}

// [ARC-19]
#[test]
fn statements_are_numbered_in_the_order_in_which_they_are_written() {
    let program = Program {
        functions: vec![everything()],
        statics: vec![Static::Text("say \"hi\"".to_owned())],
        globals: 0,
        start: None,
        main: Some(FunctionId(0)),
        tests: Vec::new(),
        effects: Vec::new(),
        members: Vec::new(),
        sites: Vec::new(),
        names: None,
    };
    assert_eq!(
        program.to_string(),
        "\
s0 = text \"say \\\"hi\\\"\"
main: f0

f0 everything(l0)
  locals: l0 flag (number), l1 s (object), l2 chosen (object), l3 t (object if l0 bit 1)
 0  l1 = static s0
 1  declare l2
 2  loop '1 {
 3    if l0 {
 4      break '1
      } else {
 5      continue '1
      }
    }
 6  switch l0 {
      0:
 7      set l2 = l1
      else:
 8      panic l1
    }
 9  block '2 {
10    dup l2
    }
11  l3 = runtime ast_text_join(l1, l2)
12  try set l0 l2 = l1[l0] = l1 l0
13  try push l0 l2 <- l1 = l1 objects l0
14  drop l2
15  return l3
"
    );
}
