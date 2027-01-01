//! How `match` lowers when its literal or tag arms share a top-level key.

use asterion_core::{
    Arm, Body, Declared, Definition, Expr, ExprId, Function, FunctionType, Integer, Literal,
    Pattern, Places, Program, Start, Ty, TypeDeclaration, Variable, VariantType,
};
use asterion_span::{Arena, ItemId, SourceFiles, SymbolTable};

/// The names and files of a program under test.
struct Names {
    symbols: SymbolTable,
    file: asterion_span::FileId,
}

impl Names {
    fn new() -> Self {
        let mut files = SourceFiles::default();
        Names {
            symbols: SymbolTable::default(),
            file: files.add("main.ast", ""),
        }
    }

    fn id(&self, name: &str) -> ItemId {
        ItemId {
            file: self.file,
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
    fn add(&mut self, expr: Expr) -> ExprId {
        self.expressions.alloc(expr)
    }

    fn literal(&mut self, literal: Literal) -> ExprId {
        self.add(Expr::Literal(literal))
    }

    fn pattern(&mut self, pattern: Pattern) -> asterion_core::PatternId {
        self.patterns.alloc(pattern)
    }

    fn arms(&mut self, patterns: Vec<Pattern>) -> Box<[Arm]> {
        patterns
            .into_iter()
            .map(|pattern| {
                let pattern = self.pattern(pattern);
                let value = self.literal(Literal::Unit);
                Arm {
                    pattern,
                    condition: None,
                    value,
                }
            })
            .collect()
    }

    fn finish(self, parameters: Vec<asterion_span::ArenaIndex<Variable>>, value: ExprId) -> Body {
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

fn function(id: ItemId, body: Body) -> Function {
    Function {
        id,
        name: "main".to_owned(),
        type_parameters: Vec::new(),
        outer: 0,
        needs: Vec::new(),
        fixed: Vec::new(),
        body,
    }
}

fn program(names: &Names, types: Vec<TypeDeclaration>, body: Body) -> Program {
    let main = names.id("main");
    Program {
        functions: vec![function(main, body)],
        main: Some(Start {
            function: main,
            failures: Vec::new(),
        }),
        declared: Declared {
            choices: Vec::new(),
            functions: vec![FunctionType {
                id: main,
                type_parameters: Vec::new(),
                parameters: Box::default(),
                result: Ty::Unit,
            }],
            types,
            effects: Vec::new(),
        },
        ..Program::default()
    }
}

/// `match "POST" { "GET" | "POST" ... }`
fn text_program() -> Program {
    let names = Names::new();
    let mut writer = Writer::default();
    let subject = writer.literal(Literal::String("POST".to_owned()));
    let arms = writer.arms(vec![
        Pattern::Literal(Literal::String("GET".to_owned())),
        Pattern::Literal(Literal::String("POST".to_owned())),
        Pattern::Literal(Literal::String("HEAD".to_owned())),
        Pattern::Literal(Literal::String("DELETE".to_owned())),
        Pattern::Any,
    ]);
    let value = writer.add(Expr::Match {
        value: subject,
        arms,
    });
    program(&names, Vec::new(), writer.finish(Vec::new(), value))
}

/// `match "PUT" { "GET" | "PUT" => () "POST" => () _ => () }`
fn or_text_program() -> Program {
    let names = Names::new();
    let mut writer = Writer::default();
    let subject = writer.literal(Literal::String("PUT".to_owned()));
    let alternatives = [
        Pattern::Literal(Literal::String("GET".to_owned())),
        Pattern::Literal(Literal::String("PUT".to_owned())),
    ];
    let alternatives = alternatives.map(|pattern| writer.pattern(pattern));
    let arms = writer.arms(vec![
        Pattern::Or(alternatives.into()),
        Pattern::Literal(Literal::String("POST".to_owned())),
        Pattern::Any,
    ]);
    let value = writer.add(Expr::Match {
        value: subject,
        arms,
    });
    program(&names, Vec::new(), writer.finish(Vec::new(), value))
}

/// `match 5 { 0 => () 1 => () 2 => () _ => () }`
fn whole_program() -> Program {
    let names = Names::new();
    let mut writer = Writer::default();
    let subject = writer.literal(Literal::Integer(5, Integer::I64));
    let arms = writer.arms(vec![
        Pattern::Literal(Literal::Integer(0, Integer::I64)),
        Pattern::Literal(Literal::Integer(1, Integer::I64)),
        Pattern::Literal(Literal::Integer(2, Integer::I64)),
        Pattern::Any,
    ]);
    let value = writer.add(Expr::Match {
        value: subject,
        arms,
    });
    program(&names, Vec::new(), writer.finish(Vec::new(), value))
}

/// `type Color = Red | Green | Blue`, and `match Color.Red { ... }`.
fn variant_program() -> Program {
    let names = Names::new();
    let color = Ty::Named {
        id: names.id("Color"),
        name: "Color".to_owned(),
        arguments: Box::default(),
    };
    let variants = ["Red", "Green", "Blue"].map(|name| VariantType {
        name: name.to_owned(),
        fields: Box::default(),
    });
    let declaration = TypeDeclaration {
        id: names.id("Color"),
        name: "Color".to_owned(),
        type_parameters: Vec::new(),
        definition: Definition::Sum(variants.into()),
    };
    let mut writer = Writer::default();
    let subject = writer.add(Expr::Create {
        ty: color,
        variant: Some("Red".to_owned()),
        fields: Box::default(),
    });
    let arms = writer.arms(vec![
        Pattern::Fields {
            variant: Some("Red".to_owned()),
            fields: Box::default(),
        },
        Pattern::Fields {
            variant: Some("Green".to_owned()),
            fields: Box::default(),
        },
        Pattern::Fields {
            variant: Some("Blue".to_owned()),
            fields: Box::default(),
        },
    ]);
    let value = writer.add(Expr::Match {
        value: subject,
        arms,
    });
    program(&names, vec![declaration], writer.finish(Vec::new(), value))
}

/// `match flag { true => () false => () }`
fn bool_program() -> Program {
    let names = Names::new();
    let mut writer = Writer::default();
    let subject = writer.literal(Literal::Bool(true));
    let arms = writer.arms(vec![
        Pattern::Literal(Literal::Bool(true)),
        Pattern::Literal(Literal::Bool(false)),
    ]);
    let value = writer.add(Expr::Match {
        value: subject,
        arms,
    });
    program(&names, Vec::new(), writer.finish(Vec::new(), value))
}

/// The number of cases of each switch in `block`, from the outside in.
fn switch_cases(block: &asterion_mir::Block) -> Vec<usize> {
    let mut found = Vec::new();
    for statement in &block.0 {
        if let asterion_mir::Statement::Switch { cases, .. } = statement {
            found.push(cases.len());
        }
        for inner in asterion_mir::blocks::inner_blocks(statement) {
            found.extend(switch_cases(inner));
        }
    }
    found
}

fn main_text(program: &Program) -> String {
    let lowered = asterion_mir_lower::lower(program).unwrap();
    let function = lowered
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    function.to_string()
}

// [EXP-12]
#[test]
fn text_literals_lower_to_a_tree_over_length_and_bytes() {
    let text = main_text(&text_program());
    assert!(text.contains("switch "), "{text}");
    assert!(text.contains("ast_text_unit"), "{text}");
    assert_eq!(text.matches("compare equal text").count(), 4, "{text}");
}

// [EXP-12]
#[test]
fn an_or_pattern_with_two_text_keys_picks_its_arm_once() {
    let text = main_text(&or_text_program());
    assert!(text.contains("chosen"), "{text}");
    assert!(text.contains("switch "), "{text}");
    assert_eq!(text.matches("compare equal text").count(), 3, "{text}");
}

// [EXP-12]
#[test]
fn whole_literals_lower_to_a_switch() {
    let text = main_text(&whole_program());
    assert!(text.contains("switch "), "{text}");
    assert!(text.contains("return "), "{text}");
}

// [EXP-12]
#[test]
fn variants_lower_to_a_switch_on_the_tag() {
    let text = main_text(&variant_program());
    assert!(text.contains("tag l"), "{text}");
    assert!(text.contains("switch "), "{text}");
    assert!(!text.contains("compare equal word"), "{text}");
}

// [EXP-12]
#[test]
fn a_match_on_every_variant_needs_no_case_for_other_tags() {
    let lowered = asterion_mir_lower::lower(&variant_program()).unwrap();
    let function = lowered
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    assert_eq!(switch_cases(&function.body), [3]);
}

// [EXP-12], [EXP-18]
#[test]
fn a_match_on_a_bool_lowers_to_a_branch() {
    let text = main_text(&bool_program());
    assert!(text.contains("if "), "{text}");
    assert!(!text.contains("switch "), "{text}");
    assert!(!text.contains("no arm"), "{text}");
}
