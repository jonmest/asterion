//! How a `for` loop is lowered, on Core that is written as the compiler writes it: a range of
//! whole numbers counts, an array and a list are walked through, and the items of any other type
//! are asked for the next element.

use std::slice;

use asterion_core::{
    Arithmetic, Arm, Body, Collection, Declared, Definition, Effects, Expr, ExprId, Field,
    FieldPattern, FieldType, Function, FunctionType, Holds, Integer, Known, Literal, LoopId,
    Number, Pattern, Places, Program, Step, Ty, TypeDeclaration, Used, Variable, VariableId,
    VariantType, Walk,
};
use asterion_span::{Arena, ItemId, SourceFiles, SymbolTable};

const I64: Ty = Ty::Integer(Integer::I64);

/// The file that a declaration is in: the prelude, or the program.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Home {
    Prelude,
    Program,
}

/// Whether a variable can change.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Not,
    Can,
}

/// The names and files of the declarations of a program.
struct Names {
    symbols: SymbolTable,
    prelude: asterion_span::FileId,
    user: asterion_span::FileId,
}

impl Names {
    fn new() -> Self {
        let mut files = SourceFiles::default();
        Names {
            symbols: SymbolTable::default(),
            prelude: files.add("prelude.ast", ""),
            user: files.add("main.ast", ""),
        }
    }

    fn id(&self, home: Home, name: &str) -> ItemId {
        ItemId {
            file: match home {
                Home::Prelude => self.prelude,
                Home::Program => self.user,
            },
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
    fn variable(&mut self, name: &str, ty: Ty, change: Change) -> VariableId {
        let name = name.to_owned();
        self.variables.alloc(Variable {
            name,
            ty,
            is_mutable: change == Change::Can,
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

    fn keep(&mut self, variable: VariableId, value: ExprId) -> Step {
        let pattern = self.patterns.alloc(Pattern::Variable(variable, None));
        Step { pattern, value }
    }

    fn call(&mut self, function: ItemId, types: &[Ty], arguments: &[VariableId]) -> ExprId {
        let arguments = arguments.iter().map(|argument| self.read(*argument));
        let arguments = arguments.collect::<Vec<_>>();
        self.add(Expr::Call {
            used: Used {
                function,
                types: types.into(),
                evidence: Box::default(),
                member: None,
            },
            arguments: arguments.into(),
            effects: Effects::none(),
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

/// What a loop goes through: where its code is, and which functions of `Iter` it calls.
struct Items {
    /// The type of the items.
    ty: Ty,
    /// The type of the state.
    state: Ty,
    /// The types that the functions of `Iter` are called with.
    types: Vec<Ty>,
    start: ItemId,
    next: ItemId,
}

/// `Some((item, next)) => { state = next; sum = sum + item }` and `_ => break`, around the calls.
fn loop_of(code: &mut Writer, items: &Items, made: ExprId, sum: VariableId) -> ExprId {
    let kept = code.variable("items", items.ty.clone(), Change::Not);
    let state = code.variable("state", items.state.clone(), Change::Can);
    let new = code.variable("next", items.state.clone(), Change::Not);
    let item = code.variable("item", I64, Change::Not);
    let first = code.call(items.start, &items.types, &[kept]);
    let steps = [code.keep(kept, made), code.keep(state, first)];
    let asked = code.call(items.next, &items.types, &[kept, state]);
    let pair = [item, new].map(|variable| Pattern::Variable(variable, None));
    let pair = pair.map(|pattern| code.patterns.alloc(pattern));
    let pair = code.patterns.alloc(Pattern::Tuple(pair.into()));
    let found = Pattern::Fields {
        variant: Some("Some".to_owned()),
        fields: [FieldPattern {
            name: "_0".to_owned(),
            pattern: pair,
        }]
        .into(),
    };
    let found = code.patterns.alloc(found);
    let (new_state, item_value) = (code.read(new), code.read(item));
    let change = code.add(Expr::Assign {
        variable: state,
        value: new_state,
    });
    let any = code.patterns.alloc(Pattern::Any);
    let round = round_of(code, sum, item_value);
    let step = Step {
        pattern: any,
        value: change,
    };
    let inside = code.add(Expr::Block {
        steps: [step].into(),
        value: round,
    });
    let id = LoopId(0);
    let end = code.add(Expr::Break(id));
    let arms = [(found, inside), (any, end)].map(|(pattern, value)| Arm {
        pattern,
        condition: None,
        value,
    });
    let value = code.add(Expr::Match {
        value: asked,
        arms: arms.into(),
    });
    let repeated = code.add(Expr::Loop { id, body: value });
    code.add(Expr::Block {
        steps: steps.into(),
        value: repeated,
    })
}

/// `sum = sum + item`
fn round_of(code: &mut Writer, sum: VariableId, item: ExprId) -> ExprId {
    let current = code.read(sum);
    let added = code.add(Expr::Arithmetic {
        operator: Arithmetic::Add,
        ty: Number::Integer(Integer::I64),
        left: current,
        right: item,
        place: None,
    });
    code.add(Expr::Assign {
        variable: sum,
        value: added,
    })
}

/// `main`: `let mut sum = 0; for item in items { sum = sum + item }; sum`, where the items are
/// `made`.
fn main_function(
    names: &Names,
    items: &Items,
    made: impl FnOnce(&mut Writer) -> ExprId,
) -> Function {
    let mut code = Writer::default();
    let sum = code.variable("sum", I64, Change::Can);
    let zero = code.number(0);
    let made = made(&mut code);
    let for_loop = loop_of(&mut code, items, made, sum);
    let any = code.patterns.alloc(Pattern::Any);
    let steps = [code.keep(sum, zero)];
    let outer = code.add(Expr::Block {
        steps: steps.into(),
        value: for_loop,
    });
    let result = code.read(sum);
    let step = Step {
        pattern: any,
        value: outer,
    };
    let value = code.add(Expr::Block {
        steps: [step].into(),
        value: result,
    });
    let id = names.id(Home::Program, "main");
    function(id, "main", code.finish(Vec::new(), value))
}

fn function(id: ItemId, name: &str, body: Body) -> Function {
    Function {
        id,
        name: name.to_owned(),
        type_parameters: Vec::new(),
        outer: 0,
        needs: Vec::new(),
        fixed: Vec::new(),
        body,
    }
}

/// A function of `Iter` that nothing runs in these programs: it panics.
fn stub(id: ItemId, name: &str, parameters: &[Ty], result: Ty) -> (Function, FunctionType) {
    let mut code = Writer::default();
    let variables = parameters
        .iter()
        .map(|ty| code.variable("parameter", ty.clone(), Change::Not))
        .collect();
    let message = code.add(Expr::Literal(Literal::String("stub".to_owned())));
    let value = code.add(Expr::Panic(message));
    let signature = FunctionType {
        id,
        type_parameters: Vec::new(),
        parameters: parameters.into(),
        result,
    };
    (function(id, name, code.finish(variables, value)), signature)
}

fn field(name: &str, ty: Ty) -> FieldType {
    FieldType {
        name: name.to_owned(),
        ty,
    }
}

fn declare(names: &Names, home: Home, name: &str, definition: Definition) -> TypeDeclaration {
    let parameters = if home == Home::Prelude {
        vec!["T".to_owned()]
    } else {
        Vec::new()
    };
    TypeDeclaration {
        id: names.id(home, name),
        name: name.to_owned(),
        type_parameters: parameters,
        definition,
    }
}

/// `Option`, `Range`, and `Countdown`, which holds the number to count down from.
fn declared_types(names: &Names) -> Vec<TypeDeclaration> {
    let t = Ty::Parameter("T".to_owned());
    let t_again = t.clone();
    let some = VariantType {
        name: "Some".to_owned(),
        fields: [field("_0", t.clone())].into(),
    };
    let none = VariantType {
        name: "None".to_owned(),
        fields: Box::default(),
    };
    let range = [
        field("first", t.clone()),
        field("last", t),
        field("step", Ty::Integer(Integer::U64)),
        field("is_empty", Ty::Bool),
    ];
    let countdown = Definition::Record([field("from", I64)].into());
    let link = VariantType {
        name: "Link".to_owned(),
        fields: [
            field("_0", t_again.clone()),
            field("_1", named(names, Home::Prelude, "List", &[t_again])),
        ]
        .into(),
    };
    let empty = VariantType {
        name: "Empty".to_owned(),
        fields: Box::default(),
    };
    vec![
        declare(
            names,
            Home::Prelude,
            "Option",
            Definition::Sum([some, none].into()),
        ),
        declare(
            names,
            Home::Prelude,
            "Range",
            Definition::Record(range.into()),
        ),
        declare(
            names,
            Home::Prelude,
            "List",
            Definition::Sum([link, empty].into()),
        ),
        declare(names, Home::Program, "Countdown", countdown),
    ]
}

fn named(names: &Names, home: Home, name: &str, arguments: &[Ty]) -> Ty {
    Ty::Named {
        id: names.id(home, name),
        name: name.to_owned(),
        arguments: arguments.into(),
    }
}

/// `0..10` as the prelude makes it, or `(0..10).reverse()` if the numbers go down.
fn range_of_ten(code: &mut Writer, ty: &Ty, [first, last]: [i128; 2]) -> ExprId {
    let first = code.number(first);
    let last = code.number(last);
    let step = code.add(Expr::Literal(Literal::Integer(1, Integer::U64)));
    let is_empty = code.add(Expr::Literal(Literal::Bool(false)));
    let fields = [
        ("first", first),
        ("last", last),
        ("step", step),
        ("is_empty", is_empty),
    ];
    let fields = fields.map(|(name, value)| Field {
        name: name.to_owned(),
        value,
    });
    code.add(Expr::Create {
        ty: ty.clone(),
        variant: None,
        fields: fields.into(),
    })
}

/// `Countdown { from: 3 }`
fn countdown_from_three(code: &mut Writer, ty: &Ty) -> ExprId {
    let value = code.number(3);
    let from = Field {
        name: "from".to_owned(),
        value,
    };
    code.add(Expr::Create {
        ty: ty.clone(),
        variant: None,
        fields: [from].into(),
    })
}

/// What the loop of `main` goes through.
#[derive(Clone, Copy)]
enum Source {
    /// `0..10` of `Range[i64]`, in the prelude.
    Range,
    /// `(0..10).reverse()` of `Range[i64]`.
    RangeDown,
    /// `[4, 5]`, an array of the prelude.
    Array,
    /// `[4, 5]`, a list of the prelude.
    List,
    /// A `Countdown` of the program, whose `Iter` has the same functions as the others.
    Countdown,
}

impl Source {
    fn home(self) -> Home {
        match self {
            Source::Countdown => Home::Program,
            Source::Range | Source::RangeDown | Source::Array | Source::List => Home::Prelude,
        }
    }

    /// The name of the type in the name of its implementation of `Iter`.
    fn name(self) -> &'static str {
        match self {
            Source::Range | Source::RangeDown => "Range[T]",
            Source::Array => "Array[T]",
            Source::List => "List[T]",
            Source::Countdown => "Countdown",
        }
    }

    /// The type of the items, and of the state.
    fn types(self, names: &Names) -> (Ty, Ty) {
        let option = || named(names, Home::Prelude, "Option", &[I64]);
        match self {
            Source::Range | Source::RangeDown => {
                (named(names, Home::Prelude, "Range", &[I64]), option())
            }
            Source::Array => (Ty::Array(Box::new(I64)), I64),
            Source::List => {
                let list = named(names, Home::Prelude, "List", &[I64]);
                (list.clone(), list)
            }
            Source::Countdown => (named(names, Home::Program, "Countdown", &[]), I64),
        }
    }

    /// The code that makes the items.
    fn make(self, code: &mut Writer, ty: &Ty) -> ExprId {
        let elements = |code: &mut Writer| [code.number(4), code.number(5)];
        match self {
            Source::Range => range_of_ten(code, ty, [0, 9]),
            Source::RangeDown => range_of_ten(code, ty, [9, 0]),
            Source::Array => {
                let elements = elements(code).into();
                code.add(Expr::Array {
                    ty: ty.clone(),
                    elements,
                })
            }
            Source::List => {
                let elements = elements(code).into();
                code.add(Expr::List {
                    ty: ty.clone(),
                    elements,
                    rest: None,
                })
            }
            Source::Countdown => countdown_from_three(code, ty),
        }
    }

    /// The collection of the library that it is, if it is one.
    fn collection(self) -> Option<Collection> {
        match self {
            Source::Range | Source::RangeDown => Some(Collection::Range),
            Source::Array => Some(Collection::Array),
            Source::List => Some(Collection::List),
            Source::Countdown => None,
        }
    }
}

/// A program whose `main` goes through the items of a source.
fn program(source: Source) -> Program {
    let names = Names::new();
    let (ty, state) = source.types(&names);
    let home = source.home();
    let start_name = format!("impl Iter for {}.start", source.name());
    let next_name = format!("impl Iter for {}.next", source.name());
    let (start, next) = (names.id(home, &start_name), names.id(home, &next_name));
    let items = Items {
        ty: ty.clone(),
        state: state.clone(),
        types: if home == Home::Prelude {
            vec![I64]
        } else {
            Vec::new()
        },
        start,
        next,
    };
    let pair = Ty::Tuple([I64, state.clone()].into());
    let result = named(&names, Home::Prelude, "Option", &[pair]);
    let both = [
        stub(start, &start_name, slice::from_ref(&ty), state.clone()),
        stub(next, &next_name, &[ty.clone(), state], result),
    ];
    let main = main_function(&names, &items, |code| source.make(code, &ty));
    let mut functions = vec![main];
    let mut signatures = Vec::new();
    for (function, signature) in both {
        functions.push(function);
        signatures.push(signature);
    }
    signatures.push(FunctionType {
        id: names.id(Home::Program, "main"),
        type_parameters: Vec::new(),
        parameters: Box::default(),
        result: Ty::Unit,
    });
    let walk = source.collection().map(|through| Walk {
        through,
        start,
        next,
    });
    Program {
        functions,
        known: Known {
            walks: walk.into_iter().collect(),
            ..Known::default()
        },
        declared: Declared {
            choices: Vec::new(),
            functions: signatures,
            types: declared_types(&names),
            effects: Vec::new(),
        },
        ..Program::default()
    }
}

/// The code of `main` after lowering.
fn lowered_main(source: Source) -> String {
    let lowered = asterion_mir_lower::lower(&program(source)).unwrap();
    let main = lowered
        .functions
        .iter()
        .find(|function| function.name == "main");
    main.unwrap().to_string()
}

// [EXP-19]
#[test]
fn a_loop_over_a_range_of_whole_numbers_counts_and_calls_nothing() {
    let code = lowered_main(Source::Range);
    assert!(code.contains("loop '"), "{code}");
    assert!(!code.contains("call"), "{code}");
    // The range, and nothing else, is an object.
    assert_eq!(code.matches("= new ").count(), 1, "{code}");
    assert!(code.contains("add i64"), "{code}");
}

/// The text of the loop in the code of `main`.
fn loop_text(code: &str) -> &str {
    code.split_once("loop '").map_or("", |(_, rest)| rest)
}

/// How many lines of a text have a part and not another.
fn lines_with(text: &str, has: &str, not: &str) -> usize {
    let lines = text.lines();
    lines
        .filter(|line| line.contains(has) && !line.contains(not))
        .count()
}

// [EXP-19]
#[test]
fn a_loop_over_a_range_adds_without_a_check_and_compares_once() {
    for source in [Source::Range, Source::RangeDown] {
        let code = lowered_main(source);
        let inside = loop_text(&code);
        // The only add that checks for overflow is the one of the sum.
        assert_eq!(lines_with(inside, "add i64", "wrapping"), 1, "{code}");
        // The number of the round, and the distance to the last one.
        assert_eq!(inside.matches("wrapping add i64").count(), 1, "{code}");
        assert_eq!(inside.matches("subtract").count(), 1, "{code}");
        assert!(inside.contains("wrapping subtract u64"), "{code}");
        assert_eq!(inside.matches("compare").count(), 1, "{code}");
    }
}

// [EXP-19]
#[test]
fn a_loop_over_a_range_tests_for_a_round_before_it_takes_the_number() {
    for source in [Source::Range, Source::RangeDown] {
        let code = lowered_main(source);
        let inside = loop_text(&code);
        let test = inside.find("break").unwrap_or(usize::MAX);
        let number = inside.find("wrapping add i64").unwrap_or(0);
        assert!(test < number, "{code}");
    }
}

// [EXP-19]
#[test]
fn a_loop_over_a_range_finds_its_distance_and_direction_before_the_loop_without_a_check() {
    // The distance up, the distance down, and the step down, so that a round tests nothing about
    // the direction.
    let code = lowered_main(Source::Range);
    let before = code.split("loop '").next().unwrap_or_default();
    assert_eq!(before.matches("wrapping subtract u64").count(), 3, "{code}");
    assert_eq!(before.matches("subtract i64").count(), 0, "{code}");
}

// [EXP-19]
#[test]
fn a_loop_over_an_array_reads_its_elements_by_position() {
    let code = lowered_main(Source::Array);
    assert!(!code.contains("call"), "{code}");
    assert!(code.contains("= element "), "{code}");
    assert!(code.contains("add usize"), "{code}");
}

// [EXP-19]
#[test]
fn a_loop_over_an_array_steps_its_position_without_a_check() {
    let code = lowered_main(Source::Array);
    let inside = loop_text(&code);
    assert_eq!(inside.matches("wrapping add usize").count(), 1, "{code}");
    assert_eq!(lines_with(inside, "add usize", "wrapping"), 0, "{code}");
}

// [EXP-19]
#[test]
fn a_loop_over_a_list_follows_its_links() {
    let code = lowered_main(Source::List);
    assert!(!code.contains("call"), "{code}");
    // The two links of the list, and nothing that a round makes.
    assert_eq!(code.matches("= new ").count(), 2, "{code}");
    assert!(code.contains("= tag "), "{code}");
}

// [EXP-19]
#[test]
fn a_loop_over_a_type_of_the_program_asks_the_functions_of_iter() {
    let code = lowered_main(Source::Countdown);
    assert!(code.contains("loop '"), "{code}");
    assert_eq!(code.matches("= call f").count(), 2, "{code}");
}
