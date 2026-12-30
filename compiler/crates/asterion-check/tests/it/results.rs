//! What the checker finds out about code.

use std::fmt::Write;
use std::sync::Arc;

use asterion_check::{Checked, Evidence, Ty, TyId};
use asterion_diag::Severity;
use asterion_resolve::{Body, Expr, Pattern};
use asterion_span::ItemId;
use proptest::prelude::{ProptestConfig, any, proptest};
use proptest::sample::{Index, select};

use crate::project::{CheckedBody, Project};

const VALID: &str = include_str!("../cases/valid.txt");
const TRAITS: &str = include_str!("../cases/traits_valid.txt");

/// A type in a short form, without the names of records and sum types.
fn write(ty: TyId, checked: &Checked, project: &Project) -> String {
    let list = |types: &[TyId]| {
        let types = types.iter().map(|ty| write(*ty, checked, project));
        types.collect::<Vec<_>>().join(", ")
    };
    match checked.types.get(ty) {
        Ty::Primitive(primitive) => primitive.name().to_owned(),
        Ty::Named(item, arguments) | Ty::Effect(item, arguments) => {
            let name = project.symbols.text(item.name);
            format!("{name}[{}]", list(arguments))
        }
        Ty::Param(param) => format!("#{}", param.position()),
        Ty::Array(element) => format!("Array[{}]", write(*element, checked, project)),
        Ty::Associated(ty) => {
            let of = write(ty.of, checked, project);
            format!("{of}.{}", project.symbols.text(ty.name))
        }
        Ty::Tuple(parts) => format!("({})", list(parts)),
        Ty::Function(function) => {
            let result = write(function.result, checked, project);
            let effects = match write(function.row, checked, project) {
                row if row == "()" => String::new(),
                row => format!(" does {row}"),
            };
            format!("fn({}) -> {result}{effects}", list(&function.parameters))
        }
        Ty::Row(row) => match &row.effects[..] {
            [only] => write(*only, checked, project),
            effects => format!("({})", list(effects)),
        },
        Ty::Error(_) | Ty::Shared(_) | Ty::Variable(_) => panic!("every type should be known"),
    }
}

/// The variables of the last function, with their types.
fn locals(program: &str) -> String {
    let project = Project::new(program);
    assert_eq!(project.problems(), Vec::<String>::new());
    let CheckedBody { body, checked, .. } = project.bodies.last().unwrap();
    let mut text = String::new();
    for (id, local) in body.locals.iter() {
        let name = project.symbols.text(local.name);
        let ty = write(*checked.locals.get(&id).unwrap(), checked, &project);
        write!(text, "{name}: {ty}; ").unwrap();
    }
    text
}

// [TYP-15], [TYP-41], [LEX-13]
#[test]
fn types_are_found_out() {
    let program = "
fn id[T](x: T) -> T { x }
fn pair[A, B](a: A, b: B) -> (A, B) { (a, b) }
fn apply[A, B](f: fn(A) -> B, x: A) -> B { f(x) }
";
    for (code, expected) in [
        ("let a = 1; let b = 1.5", "a: i32; b: f64; "),
        ("let a = 1; let b: i64 = a", "a: i64; b: i64; "),
        ("let a = 2; let b = a + 0.5", "a: f64; b: f64; "),
        ("let a = id(id(5u8))", "a: u8; "),
        (
            "let a = None; let b: Option[i32] = a",
            "a: Option[i32]; b: Option[i32]; ",
        ),
        ("let (a, b) = pair('a', ())", "a: Char; b: Unit; "),
        (
            "let a = apply(fn(x) (x, x), true)",
            "x: Bool; a: (Bool, Bool); ",
        ),
        ("let a = fn(x) x && x", "x: Bool; a: fn(Bool) -> Bool; "),
        (
            "let a = fn(x) { if x == \"\" { return 1 }; 2u8 }",
            "x: String; a: fn(String) -> u8; ",
        ),
        ("let a = id", "a: fn(i32) -> i32; "),
        (
            "let a = Some; let b = a('b')",
            "a: fn(Char) -> Option[Char]; b: Option[Char]; ",
        ),
    ] {
        let use_a = if code == "let a = id" { "a(1)" } else { "a" };
        let others = expected.matches("; ").count() > 1 && code.contains("let b");
        let use_b = if others || code.contains("(a, b)") {
            "let _ = b"
        } else {
            ""
        };
        let code = format!("{program}fn f() -> Unit {{ {code}; let _ = {use_a}; {use_b}\n }}");
        assert_eq!(locals(&code), expected, "{code}");
    }
}

/// Checks that everything that later steps need is there.
fn check_complete(body: &Body, checked: &Checked, project: &Project) {
    for (id, expr) in body.expressions.iter() {
        let ty = checked.expressions.get(&id);
        let ty = ty.unwrap_or_else(|| panic!("{:?} should have a type", expr.content));
        write(*ty, checked, project);
        let content = &expr.content;
        let is_method = matches!(content, Expr::MethodCall { .. });
        if matches!(content, Expr::Constructor(_) | Expr::Record { .. }) {
            assert!(checked.created.get(&id).is_some(), "{content:?}");
        }
        let is_function = matches!(content, Expr::Function(_) | Expr::FunctionOf { .. });
        if is_method || is_function {
            let used = checked.functions.get(&id);
            let used = used.unwrap_or_else(|| panic!("{content:?} should be known"));
            assert!(!used.evidence.contains(&Evidence::Error), "{content:?}");
        }
        if is_method || matches!(content, Expr::Call { .. }) {
            assert!(checked.arguments.get(&id).is_some(), "{content:?}");
        }
    }
    check_patterns(body, checked, project);
}

fn check_patterns(body: &Body, checked: &Checked, project: &Project) {
    for (id, pattern) in body.patterns.iter() {
        let ty = checked.patterns.get(&id).unwrap();
        write(*ty, checked, project);
        if let Pattern::Constructor { .. } = pattern.content {
            assert!(checked.expected.get(&id).is_some());
        }
    }
    for (id, _) in body.locals.iter() {
        write(*checked.locals.get(&id).unwrap(), checked, project);
    }
}

#[test]
fn valid_programs_have_all_types() {
    let programs = VALID.split("\n----\n").chain(TRAITS.split("\n----\n"));
    for program in programs {
        let project = Project::new(program);
        for CheckedBody { body, checked, .. } in &project.bodies {
            check_complete(body, checked, &project);
        }
    }
}

/// How the types in the last function implement the traits that are needed, as
/// `trait function: evidence`.
fn evidence(program: &str) -> Vec<String> {
    let project = Project::new(program);
    assert_eq!(project.problems(), Vec::<String>::new());
    let CheckedBody { checked, .. } = project.bodies.last().unwrap();
    let uses = checked.uses.iter().filter(|used| !used.evidence.is_empty());
    let lines = uses.map(|used| {
        let name = project.symbols.text(used.item.name);
        format!("{name}: {}", write_all(&used.evidence, &project))
    });
    lines.collect()
}

fn write_all(evidence: &[Evidence], project: &Project) -> String {
    let name = |item: &ItemId| project.symbols.text(item.name);
    let texts = evidence.iter().map(|evidence| match evidence {
        Evidence::Parameter { parameter, path } => {
            let path: Vec<_> = path.iter().map(name).collect();
            format!("#{} {}", parameter.position(), path.join("."))
        }
        Evidence::Implementation { item, evidence, .. } => {
            format!("{} ({})", name(item), write_all(evidence, project))
        }
        Evidence::Error => panic!("this should be known"),
    });
    texts.collect::<Vec<_>>().join(", ")
}

// [TYP-20], [TYP-35], [TYP-36]
#[test]
fn implementations_are_found() {
    let program = "
trait Show { fn show(self) -> Unit }
trait Named: Show { fn name(self) -> Unit }
impl Show for i32 { fn show(self) -> Unit { () } }
impl[T: Show] Show for Option[T] { fn show(self) -> Unit { () } }
impl[A: Show, B: Show] Show for (A, B) { fn show(self) -> Unit { () } }
fn print[T: Show](x: T) -> Unit { () }
";
    for (code, expected) in [
        ("print(1)", "print: impl Show for i32 ()"),
        ("1.show()", "Show.show: impl Show for i32 ()"),
        ("x.show()", "Show.show: #0 Named.Show"),
        (
            "print((Some(x), 1))",
            "print: impl Show for (A,B) (impl Show for Option[T] (#0 Named.Show), impl Show for i32 ())",
        ),
    ] {
        let program = format!("{program}fn f[T: Named](x: T) -> Unit {{ {code} }}");
        assert_eq!(evidence(&program), [expected], "{code}");
    }
}

#[test]
fn comments_and_other_functions_change_nothing() {
    let before = "fn f(x: i32) -> i32 { g(x) + 1 }\nfn g(x: i32) -> i32 { x }";
    let after =
        "// text\nfn f(x: i32) -> i32 {\n  // more\n  g(x) + 1 }\nfn g(x: i32) -> i32 { \"a\" }";
    let (before, after) = (Project::new(before), Project::new(after));
    let f = |project: &Project| {
        let mut bodies = project.bodies.iter();
        let found = bodies.find(|found| project.symbols.text(found.item.name) == "f");
        Arc::clone(&found.unwrap().checked)
    };
    assert_eq!(f(&before), f(&after));
    assert_eq!(after.problems().len(), 1);
}

fn programs() -> Vec<&'static str> {
    let files = [
        VALID,
        TRAITS,
        include_str!("../cases/traits.txt"),
        include_str!("../cases/trait_functions.txt"),
        include_str!("../cases/trait_calls.txt"),
        include_str!("../cases/bounds.txt"),
        include_str!("../cases/types.txt"),
        include_str!("../cases/calls.txt"),
        include_str!("../cases/data.txt"),
        include_str!("../cases/matches.txt"),
        include_str!("../cases/declarations.txt"),
    ];
    files
        .iter()
        .flat_map(|file| file.split("\n----\n"))
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..ProptestConfig::default() })]

    /// Code with any mistake gives errors about the code, never about the compiler. If there are
    /// none, all types are known.
    #[test]
    fn broken_programs_are_understood(
        program in select(programs()),
        start in any::<Index>(),
        length in 0_usize..12,
        replacement in select(vec![
            "", " ", "(", "}", ".", "Open", "x", "|", "=", "_", "1", "None", "Some(x)", "T", "?",
            "fn(x) x", "(x, 1)", "return", "\"a\"", "i32",
        ]),
    ) {
        let positions: Vec<_> = program.char_indices().map(|(position, _)| position).collect();
        let start = start.index(positions.len());
        let end = (start + length).min(positions.len() - 1);
        let mut broken = program.to_owned();
        broken.replace_range(positions[start]..positions[end], replacement);
        let files = |text: &str| text.matches("//! file: ").count();
        let has_path = |file: &str| file.contains('\n') && !file.starts_with('\n');
        if !broken.split("//! file: ").skip(1).all(has_path) || files(&broken) != files(program) {
            return Ok(());
        }
        let project = Project::new(&broken);
        let problems = project.problems();
        let error = Severity::Error.to_string();
        if !problems.iter().any(|problem| problem.contains(&error)) {
            for CheckedBody { body, checked, .. } in &project.bodies {
                check_complete(body, checked, &project);
            }
        }
    }
}
