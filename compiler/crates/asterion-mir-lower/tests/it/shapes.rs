//! A generic function gets a copy for each shape of its type parameters that a call knows.

use asterion_core::{
    Body, Declared, Effects, Expr, Function, FunctionType, Holds, Integer, Literal, Pattern,
    Places, Program, Start, Step, Ty, Used, Variable,
};
use asterion_mir::Class;
use asterion_span::{Arena, ArenaIndex, ItemId, SourceFiles, SymbolTable};

const I64: Ty = Ty::Integer(Integer::I64);

/// The names and files of the declarations of a program.
struct Names {
    symbols: SymbolTable,
    user: asterion_span::FileId,
}

impl Names {
    fn new() -> Self {
        let mut files = SourceFiles::default();
        Names {
            symbols: SymbolTable::default(),
            user: files.add("main.ast", ""),
        }
    }

    fn id(&self, name: &str) -> ItemId {
        ItemId {
            file: self.user,
            name: self.symbols.intern(name),
            earlier_duplicates: 0,
        }
    }
}

/// The code of a function while it is written.
#[derive(Default)]
struct Writer {
    expressions: Arena<Expr>,
    patterns: Arena<Pattern>,
    variables: Arena<Variable>,
}

impl Writer {
    fn variable(&mut self, name: &str, ty: Ty) -> ArenaIndex<Variable> {
        self.variables.alloc(Variable {
            name: name.to_owned(),
            ty,
            is_mutable: false,
            holds: Holds::Value,
        })
    }

    fn add(&mut self, expr: Expr) -> ArenaIndex<Expr> {
        self.expressions.alloc(expr)
    }

    fn call(
        &mut self,
        function: ItemId,
        types: &[Ty],
        argument: ArenaIndex<Expr>,
    ) -> ArenaIndex<Expr> {
        self.add(Expr::Call {
            used: Used {
                function,
                types: types.into(),
                evidence: Box::default(),
                member: None,
            },
            arguments: [argument].into(),
            effects: Effects::none(),
        })
    }

    fn finish(self, parameters: Vec<ArenaIndex<Variable>>, value: ArenaIndex<Expr>) -> Body {
        Body {
            expressions: self.expressions,
            patterns: self.patterns,
            variables: self.variables,
            parameters,
            effects: Ty::pure(),
            value,
            places: Places::default(),
        }
    }
}

fn function(id: ItemId, name: &str, type_parameters: Vec<String>, body: Body) -> Function {
    Function {
        id,
        name: name.to_owned(),
        type_parameters,
        outer: 0,
        needs: Vec::new(),
        fixed: Vec::new(),
        body,
    }
}

/// `fn keep[T](value: T) -> T { value }` with `main` calling it with `i64` and `String`.
fn program() -> Program {
    let names = Names::new();
    let parameter = Ty::Parameter("T".to_owned());
    let mut keep = Writer::default();
    let value = keep.variable("value", parameter.clone());
    let read = keep.add(Expr::Variable(value));
    let keep_id = names.id("keep");
    let keep = function(
        keep_id,
        "keep",
        vec!["T".to_owned()],
        keep.finish(vec![value], read),
    );
    let main_id = names.id("main");
    let main = main_function(main_id, keep_id);
    let keep_type = FunctionType {
        id: keep_id,
        type_parameters: vec!["T".to_owned()],
        parameters: [parameter.clone()].into(),
        result: parameter,
    };
    let main_type = FunctionType {
        id: main_id,
        type_parameters: Vec::new(),
        parameters: Box::default(),
        result: Ty::Unit,
    };
    Program {
        functions: vec![keep, main],
        main: Some(Start {
            function: main_id,
            failures: Vec::new(),
        }),
        declared: Declared {
            choices: Vec::new(),
            functions: vec![keep_type, main_type],
            types: Vec::new(),
            effects: Vec::new(),
        },
        ..Program::default()
    }
}

/// `main` calls `keep` with an `i64` and a `String` and gives back unit.
fn main_function(main_id: ItemId, keep_id: ItemId) -> Function {
    let mut main = Writer::default();
    let number = main.add(Expr::Literal(Literal::Integer(7, Integer::I64)));
    let text = main.add(Expr::Literal(Literal::String("hi".to_owned())));
    let first = main.call(keep_id, &[I64], number);
    let second = main.call(keep_id, &[Ty::String], text);
    let first_pattern = main.patterns.alloc(Pattern::Any);
    let second_pattern = main.patterns.alloc(Pattern::Any);
    let unit = main.add(Expr::Literal(Literal::Unit));
    let steps = [
        Step {
            pattern: first_pattern,
            value: first,
        },
        Step {
            pattern: second_pattern,
            value: second,
        },
    ];
    let value = main.add(Expr::Block {
        steps: steps.into(),
        value: unit,
    });
    function(main_id, "main", Vec::new(), main.finish(Vec::new(), value))
}

// [TYP-14]
#[test]
fn a_generic_function_gets_a_copy_for_each_shape_that_a_call_knows() {
    let lowered = asterion_mir_lower::lower(&program()).unwrap();
    let keeps: Vec<_> = lowered
        .functions
        .iter()
        .filter(|function| function.name == "keep")
        .collect();
    assert_eq!(keeps.len(), 3, "{lowered}");
    let classes: Vec<Option<Class>> = keeps
        .iter()
        .map(|function| {
            function.parameters.get(1).and_then(|parameter| {
                let local = function.locals.get(usize::try_from(parameter.0).ok()?)?;
                Some(local.class)
            })
        })
        .collect();
    assert!(classes.contains(&Some(Class::Number)), "{lowered}");
    assert!(classes.contains(&Some(Class::Object)), "{lowered}");
    assert!(
        classes
            .iter()
            .any(|class| matches!(class, Some(Class::Unknown { .. }))),
        "{lowered}"
    );
}
