//! How the JavaScript looks.

use asterion_core::{
    Arithmetic, Arm, Body, Comparison, Effects, Expr, ExprId, Function, Holds, Integer, Literal,
    Number, Pattern, Places, Program, Step, Test, Ty, Used, Variable, VariableId,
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
