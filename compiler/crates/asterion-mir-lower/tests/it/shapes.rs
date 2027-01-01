//! A generic function gets a copy for each shape of its type parameters that a call knows.

use asterion_core::{
    Body, Declared, Definition, Effects, Expr, Field, FieldType, Float, Function, FunctionType,
    Holds, Integer, Literal, Pattern, Places, Program, Start, Step, Ty, TypeDeclaration, Used,
    Variable,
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

    fn array(&mut self, ty: Ty, element: ArenaIndex<Expr>) -> ArenaIndex<Expr> {
        self.add(Expr::Array {
            ty,
            elements: [element].into(),
        })
    }

    fn keep(&mut self, keep: ItemId, ty: Ty, value: ArenaIndex<Expr>) -> Step {
        let called = self.call(keep, &[ty], value);
        Step {
            pattern: self.patterns.alloc(Pattern::Any),
            value: called,
        }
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

/// `main` calls `keep` with numbers of two widths, a text, and arrays of both, and gives back unit.
fn main_function(main_id: ItemId, keep_id: ItemId) -> Function {
    let mut main = Writer::default();
    let number = main.add(Expr::Literal(Literal::Integer(7, Integer::I64)));
    let float = main.add(Expr::Literal(Literal::Float("2.5".to_owned(), Float::F64)));
    let text = main.add(Expr::Literal(Literal::String("hi".to_owned())));
    let one = main.add(Expr::Literal(Literal::Integer(1, Integer::I64)));
    let numbers = main.array(Ty::Array(Box::new(I64)), one);
    let word = main.add(Expr::Literal(Literal::String("a".to_owned())));
    let words = main.array(Ty::Array(Box::new(Ty::String)), word);
    let steps = [
        main.keep(keep_id, I64, number),
        main.keep(keep_id, Ty::Float(Float::F64), float),
        main.keep(keep_id, Ty::String, text),
        main.keep(keep_id, Ty::Array(Box::new(I64)), numbers),
        main.keep(keep_id, Ty::Array(Box::new(Ty::String)), words),
    ];
    let unit = main.add(Expr::Literal(Literal::Unit));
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
    assert_eq!(keeps.len(), 6, "{lowered}");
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

/// `type Age = { years: i64 }`, with `make(years)` and `read(age)`, both flat.
fn flat_program() -> Program {
    let names = Names::new();
    let age_id = names.id("Age");
    let age = Ty::Named {
        id: age_id,
        name: "Age".to_owned(),
        arguments: Box::default(),
    };
    let make_id = names.id("make");
    let read_id = names.id("read");
    let functions = vec![
        make_age(make_id, age.clone()),
        read_age(read_id, age.clone()),
    ];
    let function_type = |id: ItemId, parameters: Box<[Ty]>, result: Ty| FunctionType {
        id,
        type_parameters: Vec::new(),
        parameters,
        result,
    };
    Program {
        functions,
        declared: Declared {
            choices: Vec::new(),
            functions: vec![
                function_type(make_id, [I64].into(), age.clone()),
                function_type(read_id, [age].into(), I64),
            ],
            types: vec![TypeDeclaration {
                id: age_id,
                name: "Age".to_owned(),
                type_parameters: Vec::new(),
                definition: Definition::Record(
                    [FieldType {
                        name: "years".to_owned(),
                        ty: I64,
                    }]
                    .into(),
                ),
            }],
            effects: Vec::new(),
        },
        ..Program::default()
    }
}

/// `fn make(years: i64) -> Age { Age { years } }`
fn make_age(id: ItemId, age: Ty) -> Function {
    let mut make = Writer::default();
    let years = make.variable("years", I64);
    let value = make.add(Expr::Variable(years));
    let field = Field {
        name: "years".to_owned(),
        value,
    };
    let record = make.add(Expr::Create {
        ty: age,
        variant: None,
        fields: [field].into(),
    });
    function(id, "make", Vec::new(), make.finish(vec![years], record))
}

/// `fn read(age: Age) -> i64 { age.years }`
fn read_age(id: ItemId, age: Ty) -> Function {
    let mut read = Writer::default();
    let parameter = read.variable("age", age);
    let value = read.add(Expr::Variable(parameter));
    let field = read.add(Expr::Field {
        value,
        name: "years".to_owned(),
    });
    function(id, "read", Vec::new(), read.finish(vec![parameter], field))
}

// [TYP-07]
#[test]
fn a_record_of_one_number_has_no_object() {
    let lowered = asterion_mir_lower::lower(&flat_program()).unwrap();
    for name in ["make", "read"] {
        let function = lowered
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap();
        let text = function.to_string();
        assert!(!text.contains("new "), "{text}");
        assert!(!text.contains("field "), "{text}");
        assert!(
            function
                .locals
                .iter()
                .all(|local| local.class == Class::Number)
        );
    }
}

/// A call to a function of the program without type parameters, evidence, or a member.
fn direct_call(function: ItemId) -> Used {
    Used {
        function,
        types: Box::default(),
        evidence: Box::default(),
        member: None,
    }
}

/// An integer literal in the code that is being written.
fn number_literal(writer: &mut Writer, number: i128) -> asterion_core::ExprId {
    writer.add(Expr::Literal(Literal::Integer(number, Integer::I64)))
}

/// `fn make(work: i64, value: i64) -> Packet { Packet { work, value } }`
fn make_packet_fn(id: ItemId, packet: &Ty) -> Function {
    use asterion_core::Field as CoreField;
    let mut writer = Writer::default();
    let work = writer.variable("work", I64);
    let value = writer.variable("value", I64);
    let work_v = writer.add(Expr::Variable(work));
    let value_v = writer.add(Expr::Variable(value));
    let create = writer.add(Expr::Create {
        ty: packet.clone(),
        variant: None,
        fields: [
            CoreField {
                name: "work".to_owned(),
                value: work_v,
            },
            CoreField {
                name: "value".to_owned(),
                value: value_v,
            },
        ]
        .into(),
    });
    function(
        id,
        "make",
        Vec::new(),
        writer.finish(vec![work, value], create),
    )
}

/// `fn sum(packet: Packet) -> i64 { packet.work + packet.value }`
fn sum_packet_fn(id: ItemId, packet: &Ty) -> Function {
    use asterion_core::{Arithmetic, Number};
    let mut writer = Writer::default();
    let packet_v = writer.variable("packet", packet.clone());
    let whole = writer.add(Expr::Variable(packet_v));
    let left = writer.add(Expr::Field {
        value: whole,
        name: "work".to_owned(),
    });
    let whole = writer.add(Expr::Variable(packet_v));
    let right = writer.add(Expr::Field {
        value: whole,
        name: "value".to_owned(),
    });
    let add = writer.add(Expr::Arithmetic {
        operator: Arithmetic::Add,
        ty: Number::Integer(Integer::I64),
        left,
        right,
        place: None,
    });
    function(id, "sum", Vec::new(), writer.finish(vec![packet_v], add))
}

/// `main` makes a `Packet`, sums one, builds an array of two, and calls `make` again.
fn main_two_word_fn(id: ItemId, make_id: ItemId, sum_id: ItemId, packet: &Ty) -> Function {
    let mut writer = Writer::default();
    let one = number_literal(&mut writer, 1);
    let two = number_literal(&mut writer, 2);
    let three = number_literal(&mut writer, 3);
    let four = number_literal(&mut writer, 4);
    let first = writer.add(Expr::Call {
        used: direct_call(make_id),
        arguments: [one, two].into(),
        effects: Effects::none(),
    });
    let second = writer.add(Expr::Call {
        used: direct_call(make_id),
        arguments: [three, four].into(),
        effects: Effects::none(),
    });
    let array = writer.add(Expr::Array {
        ty: Ty::Array(Box::new(packet.clone())),
        elements: [first, second].into(),
    });
    let packet_v = writer.variable("packet", packet.clone());
    let packet_read = writer.add(Expr::Variable(packet_v));
    let summed = writer.add(Expr::Call {
        used: direct_call(sum_id),
        arguments: [packet_read].into(),
        effects: Effects::none(),
    });
    let items_v = writer.variable("items", Ty::Array(Box::new(packet.clone())));
    let five = number_literal(&mut writer, 5);
    let six = number_literal(&mut writer, 6);
    let third = writer.add(Expr::Call {
        used: direct_call(make_id),
        arguments: [five, six].into(),
        effects: Effects::none(),
    });
    let steps = [
        Step {
            pattern: writer.patterns.alloc(Pattern::Variable(packet_v, None)),
            value: third,
        },
        Step {
            pattern: writer.patterns.alloc(Pattern::Any),
            value: summed,
        },
        Step {
            pattern: writer.patterns.alloc(Pattern::Variable(items_v, None)),
            value: array,
        },
    ];
    let unit = writer.add(Expr::Literal(Literal::Unit));
    let block = writer.add(Expr::Block {
        steps: steps.into(),
        value: unit,
    });
    function(id, "main", Vec::new(), writer.finish(Vec::new(), block))
}

/// The declaration of `Packet`.
fn packet_declaration(packet_id: ItemId) -> TypeDeclaration {
    let fields = [
        FieldType {
            name: "work".to_owned(),
            ty: I64,
        },
        FieldType {
            name: "value".to_owned(),
            ty: I64,
        },
    ];
    TypeDeclaration {
        id: packet_id,
        name: "Packet".to_owned(),
        type_parameters: Vec::new(),
        definition: Definition::Record(fields.into()),
    }
}

/// A program with `type Packet = { work: i64, value: i64 }`, a function that makes one, one that
/// reads both fields, and a `main` that makes one and an array of two.
fn two_word_program() -> Program {
    let names = Names::new();
    let packet_id = names.id("Packet");
    let packet = Ty::Named {
        id: packet_id,
        name: "Packet".to_owned(),
        arguments: Box::default(),
    };
    let make_id = names.id("make");
    let sum_id = names.id("sum");
    let main_id = names.id("main");
    let function_type = |id: ItemId, parameters: Box<[Ty]>, result: Ty| FunctionType {
        id,
        type_parameters: Vec::new(),
        parameters,
        result,
    };
    let declared = Declared {
        choices: Vec::new(),
        functions: vec![
            function_type(make_id, [I64, I64].into(), packet.clone()),
            function_type(sum_id, [packet.clone()].into(), I64),
            function_type(main_id, Box::default(), Ty::Unit),
        ],
        types: vec![packet_declaration(packet_id)],
        effects: Vec::new(),
    };
    Program {
        functions: vec![
            make_packet_fn(make_id, &packet),
            sum_packet_fn(sum_id, &packet),
            main_two_word_fn(main_id, make_id, sum_id, &packet),
        ],
        main: Some(Start {
            function: main_id,
            failures: Vec::new(),
        }),
        declared,
        ..Program::default()
    }
}

// [TYP-07]
#[test]
fn a_record_of_two_numbers_is_two_words_with_no_object() {
    let lowered = asterion_mir_lower::lower(&two_word_program()).unwrap();
    for name in ["make", "sum", "main"] {
        let function = lowered
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap();
        let text = function.to_string();
        assert!(!text.contains("new "), "{name}:\n{text}");
        assert!(!text.contains("field "), "{name}:\n{text}");
        let objects: Vec<_> = function
            .locals
            .iter()
            .filter(|local| local.class == Class::Object)
            .collect();
        if name == "main" {
            assert!(objects.len() <= 2, "{name}:\n{text}");
        } else {
            assert!(objects.is_empty(), "{name}:\n{text}");
        }
    }
    let make = lowered
        .functions
        .iter()
        .find(|function| function.name == "make")
        .unwrap();
    assert_eq!(make.further.len(), 1, "{make}");
    let sum = lowered
        .functions
        .iter()
        .find(|function| function.name == "sum")
        .unwrap();
    assert_eq!(sum.parameters.len(), 2, "{sum}");
    let main = lowered
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    assert!(main.to_string().contains("array of 2 words"), "{main}");
}
