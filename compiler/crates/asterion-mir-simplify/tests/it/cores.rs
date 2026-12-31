//! The simplifier with one processor and with many.

use std::num::NonZeroUsize;

use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, Holds, Local, LocalId, Program, Site, SiteId,
    Statement, Static, StaticId, Taken, Value,
};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

const COUNT: u32 = 150;

/// A small function that panics if it gets zero, and else calls others: those with half of its number, and the
/// one beside it, so that two functions each call each other. Every call and every panic has a place.
fn function(id: u32) -> Function {
    let local = |name: &str, class, site| Local {
        name: name.to_owned(),
        class,
        site,
        holds: Holds::Value,
    };
    let called = [id / 2 + 1, id ^ 1, id / 3 + 40];
    let called = called.into_iter().filter(|called| *called < COUNT);
    let mut locals = vec![
        local("n", Class::Number, None),
        local("message", Class::Object, None),
    ];
    let mut body = vec![Statement::If {
        condition: LocalId(0),
        then: Block::default(),
        otherwise: Block(vec![
            Statement::Let(LocalId(1), Value::Static(StaticId(0))),
            Statement::Panic(LocalId(1), Some(SiteId(2 * id))),
        ]),
    }];
    let mut last = LocalId(0);
    for (position, called) in (2..).zip(called) {
        locals.push(local("result", Class::Number, Some(SiteId(2 * id + 1))));
        let call = Value::Call(FunctionId(called), vec![last], Taken::NOTHING);
        last = LocalId(position);
        body.push(Statement::Let(last, call));
    }
    body.push(Statement::Return(last));
    Function {
        name: format!("f{id}"),
        convention: Convention::Code,
        parameters: vec![LocalId(0)],
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals,
        body: Block(body),
    }
}

fn program() -> Program {
    let sites = (0..2 * COUNT).map(|line| Site {
        function: format!("f{}", line / 2),
        file: "src/main.ast".to_owned(),
        line,
        is_listed: true,
        inside: None,
    });
    Program {
        functions: (0..COUNT).map(function).collect(),
        statics: vec![Static::Text("zero".to_owned())],
        main: Some(FunctionId(COUNT - 1)),
        sites: sites.collect(),
        ..Program::default()
    }
}

// [ARC-25], [MODE-42]
#[test]
fn a_program_is_the_same_with_one_processor_and_with_many() {
    let one = asterion_mir_simplify::simplify(program(), Cores::ONE);
    let mistakes = asterion_mir_verify::verify(&one, Stage::Lowered, Cores::ONE);
    assert!(mistakes.is_empty(), "{}", mistakes.len());
    let inside = one.sites.iter().filter(|site| site.inside.is_some());
    assert!(inside.count() > 50, "{} places", one.sites.len());
    for count in [2, 5, 32] {
        let cores = Cores::new(NonZeroUsize::new(count).unwrap());
        for _ in 0..5 {
            assert!(
                asterion_mir_simplify::simplify(program(), cores) == one,
                "{count} processors"
            );
        }
    }
}
