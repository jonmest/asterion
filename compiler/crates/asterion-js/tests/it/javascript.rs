//! How the JavaScript looks.

use asterion_core::{
    Arithmetic, Arm, Body, BuiltIn, Comparison, Effects, Expr, ExprId, Float, Function, Holds,
    Integer, Literal, Number, Pattern, Places, Program, Step, Test, TextOperation, Ty, Used,
    Variable, VariableId,
};
use asterion_span::{Arena, ItemId, SourceFiles, SymbolTable};
use insta::assert_snapshot;

const I64: Ty = Ty::Integer(Integer::I64);

/// The code of a function while it is written.
#[derive(Default)]
struct Writer {
    expressions: Arena<Expr>,
    patterns: Arena<Pattern>,
    variables: Arena<Variable>,
}

impl Writer {
    fn variable(&mut self, name: &str, ty: Ty) -> VariableId {
        let name = name.to_owned();
        self.variables.alloc(Variable {
            name,
            ty,
            is_mutable: false,
            holds: Holds::Value,
        })
    }

    fn add(&mut self, expr: Expr) -> ExprId {
        self.expressions.alloc(expr)
    }

    fn read(&mut self, variable: VariableId) -> ExprId {
        self.add(Expr::Variable(variable))
    }

    fn number(&mut self, value: i128) -> ExprId {
        self.add(Expr::Literal(Literal::Integer(value, Integer::I64)))
    }

    fn arithmetic(&mut self, operator: Arithmetic, left: ExprId, right: ExprId) -> ExprId {
        let ty = Integer::I64;
        self.add(Expr::Arithmetic {
            operator,
            ty: Number::Integer(ty),
            left,
            right,
            place: None,
        })
    }

    fn choice(&mut self, condition: ExprId, when_true: ExprId, when_false: ExprId) -> ExprId {
        let arms = [(true, when_true), (false, when_false)].map(|(pattern, value)| Arm {
            pattern: self
                .patterns
                .alloc(Pattern::Literal(Literal::Bool(pattern))),
            condition: None,
            value,
        });
        self.add(Expr::Match {
            value: condition,
            arms: arms.into(),
        })
    }

    fn finish(self, parameters: Vec<VariableId>, value: ExprId) -> Body {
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

fn function_id() -> ItemId {
    ItemId {
        file: SourceFiles::default().add("main.ast", ""),
        name: SymbolTable::default().intern("sum"),
        earlier_duplicates: 0,
    }
}

/// The code after the runtime.
fn code_of(text: &str) -> &str {
    text.split_once("\n})();\n").map_or(text, |(_, code)| code)
}

/// `if new == 0 { total } else { sum(new - 1, total + new) }`
fn sum() -> Function {
    let mut code = Writer::default();
    let parameters = vec![code.variable("new", I64), code.variable("total", I64)];
    let (new, total) = (code.read(parameters[0]), code.read(parameters[1]));
    let (zero, one) = (code.number(0), code.number(1));
    let is_done = code.add(Expr::Compare {
        ty: I64,
        operator: Comparison::Equal,
        left: new,
        right: zero,
    });
    let arguments = [
        code.arithmetic(Arithmetic::Subtract, new, one),
        code.arithmetic(Arithmetic::Add, total, new),
    ];
    let again = code.add(Expr::Call {
        used: Used {
            function: function_id(),
            types: Box::default(),
            evidence: Box::default(),
            member: None,
        },
        arguments: arguments.into(),
        effects: Effects::none(),
    });
    let value = code.choice(is_done, total, again);
    Function {
        id: function_id(),
        name: "sum".to_owned(),
        type_parameters: Vec::new(),
        outer: 0,
        needs: Vec::new(),
        fixed: Vec::new(),
        body: code.finish(parameters, value),
    }
}

/// `let x = if true { let x = -1; x } else { 2 }; if x == -1 { panic("a\n") }`
fn test() -> Test {
    let mut code = Writer::default();
    let (inner, outer) = (code.variable("x", I64), code.variable("x", I64));
    let minus_one = code.number(-1);
    let read_inner = code.read(inner);
    let keep_inner = code.patterns.alloc(Pattern::Variable(inner, None));
    let keep_outer = code.patterns.alloc(Pattern::Variable(outer, None));
    let block = code.add(Expr::Block {
        steps: [Step {
            pattern: keep_inner,
            value: minus_one,
        }]
        .into(),
        value: read_inner,
    });
    let (condition, two) = (code.add(Expr::Literal(Literal::Bool(true))), code.number(2));
    let first = code.choice(condition, block, two);
    let read_outer = code.read(outer);
    let is_minus_one = code.add(Expr::Compare {
        ty: I64,
        operator: Comparison::Equal,
        left: read_outer,
        right: minus_one,
    });
    let message = code.add(Expr::Literal(Literal::String("a\n".to_owned())));
    let panic = code.add(Expr::Panic(message));
    let unit = code.add(Expr::Literal(Literal::Unit));
    let last = code.choice(is_minus_one, panic, unit);
    let value = code.add(Expr::Block {
        steps: [Step {
            pattern: keep_outer,
            value: first,
        }]
        .into(),
        value: last,
    });
    Test {
        module: "main".to_owned(),
        name: "blocks".to_owned(),
        body: code.finish(Vec::new(), value),
        failures: Vec::new(),
    }
}

#[test]
fn functions_and_tests() {
    let program = Program {
        functions: vec![sum()],
        tests: vec![test()],
        ..Program::default()
    };
    let text = asterion_js::tests(&program, &["./".to_owned()]);
    // What comes before is the same for every program.
    let (_, code) = text.split_once("\n})();\n").unwrap();
    assert_snapshot!(code);
}

#[test]
fn fieldless_values_share_one_constant() {
    let mut code = Writer::default();
    let none = code.add(Expr::Create {
        ty: Ty::Unit,
        variant: Some("None".to_owned()),
        fields: Box::default(),
    });
    let again = code.add(Expr::Create {
        ty: Ty::Unit,
        variant: Some("None".to_owned()),
        fields: Box::default(),
    });
    let less = code.add(Expr::Create {
        ty: Ty::Unit,
        variant: Some("Less".to_owned()),
        fields: Box::default(),
    });
    let value = code.add(Expr::Tuple(vec![none, again, less].into()));
    let test = Test {
        module: "main".to_owned(),
        name: "values".to_owned(),
        body: code.finish(Vec::new(), value),
        failures: Vec::new(),
    };
    let program = Program {
        tests: vec![test],
        ..Program::default()
    };
    let text = asterion_js::tests(&program, &["./".to_owned()]);
    let code = code_of(&text);
    assert!(
        code.contains("const $const0 = { tag: \"None\" };"),
        "{code}"
    );
    assert!(
        code.contains("const $const1 = { tag: \"Less\" };"),
        "{code}"
    );
    assert!(code.contains("[$const0, $const0, $const1]"), "{code}");
}

#[test]
fn empty_lists_share_one_constant() {
    let mut code = Writer::default();
    let empty = code.add(Expr::List {
        ty: Ty::Unit,
        elements: Box::default(),
        rest: None,
    });
    let value = code.add(Expr::Tuple(vec![empty, empty].into()));
    let test = Test {
        module: "main".to_owned(),
        name: "lists".to_owned(),
        body: code.finish(Vec::new(), value),
        failures: Vec::new(),
    };
    let program = Program {
        tests: vec![test],
        ..Program::default()
    };
    let text = asterion_js::tests(&program, &["./".to_owned()]);
    let code = code_of(&text);
    assert!(
        code.contains("const $const0 = { tag: \"Empty\" };"),
        "{code}"
    );
    assert!(code.contains("[$const0, $const0]"), "{code}");
    assert!(!code.contains("$.list([])"), "{code}");
}

#[test]
fn a_value_looked_at_once_stays_in_the_expression() {
    let mut code = Writer::default();
    let subject = code.add(Expr::Literal(Literal::String("v".to_owned())));
    let yes = code.add(Expr::Literal(Literal::Bool(true)));
    let no = code.add(Expr::Literal(Literal::Bool(false)));
    let less = code.patterns.alloc(Pattern::Fields {
        variant: Some("Less".to_owned()),
        fields: Box::default(),
    });
    let any = code.patterns.alloc(Pattern::Any);
    let matched = code.add(Expr::Match {
        value: subject,
        arms: vec![
            Arm {
                pattern: less,
                condition: None,
                value: yes,
            },
            Arm {
                pattern: any,
                condition: None,
                value: no,
            },
        ]
        .into(),
    });
    let value = code.add(Expr::Tuple(vec![matched].into()));
    let test = Test {
        module: "main".to_owned(),
        name: "matches".to_owned(),
        body: code.finish(Vec::new(), value),
        failures: Vec::new(),
    };
    let program = Program {
        tests: vec![test],
        ..Program::default()
    };
    let text = asterion_js::tests(&program, &["./".to_owned()]);
    let code = code_of(&text);
    assert!(
        code.contains("\"v\".tag === \"Less\" ? true : false"),
        "{code}"
    );
    assert!(!code.contains("(() =>"), "{code}");
    assert!(!code.contains("const value"), "{code}");
}

#[test]
fn simple_builtins_stay_in_the_expression() {
    let mut code = Writer::default();
    let x = code.variable("x", I64);
    let text = code.variable("text", Ty::String);
    let items = code.variable("items", Ty::Array(Box::new(I64)));
    let items_read = code.read(items);
    let text_read = code.read(text);
    let x_for_convert = code.read(x);
    let x_for_narrow = code.read(x);
    let part = code.add(Expr::Literal(Literal::String("a".to_owned())));
    let length = code.add(Expr::BuiltIn {
        function: BuiltIn::ArrayLength,
        arguments: vec![items_read].into(),
        effects: Effects::none(),
    });
    let contains = code.add(Expr::BuiltIn {
        function: BuiltIn::Text(TextOperation::Contains),
        arguments: vec![text_read, part].into(),
        effects: Effects::none(),
    });
    let converted = code.add(Expr::BuiltIn {
        function: BuiltIn::Convert(Number::Integer(Integer::I32), Number::Integer(Integer::I64)),
        arguments: vec![x_for_convert].into(),
        effects: Effects::none(),
    });
    let narrowed = code.add(Expr::BuiltIn {
        function: BuiltIn::Narrow(Number::Float(Float::F64), Integer::I64),
        arguments: vec![x_for_narrow].into(),
        effects: Effects::none(),
    });
    let value = code.add(Expr::Tuple(
        vec![length, contains, converted, narrowed].into(),
    ));
    let test = Test {
        module: "main".to_owned(),
        name: "builtins".to_owned(),
        body: code.finish(Vec::new(), value),
        failures: Vec::new(),
    };
    let program = Program {
        tests: vec![test],
        ..Program::default()
    };
    let text = asterion_js::tests(&program, &["./".to_owned()]);
    let code = code_of(&text);
    assert!(code.contains("items.length"), "{code}");
    assert!(code.contains("text.includes(\"a\")"), "{code}");
    assert!(code.contains("BigInt(x)"), "{code}");
    assert!(code.contains("BigInt(Math.trunc(x))"), "{code}");
    assert!(!code.contains("$.array_length"), "{code}");
    assert!(!code.contains("$.text_contains"), "{code}");
    assert!(!code.contains("$.convert_i32_to_i64"), "{code}");
    assert!(!code.contains("$.narrow_f64_to_i64"), "{code}");
}
