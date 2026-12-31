//! Programs that would take forever, or too much memory, without limits (ARC-20).

use std::fmt::Write;

use crate::project::Project;

fn only_problem(program: &str) -> String {
    let problems = Project::new(program).problems();
    let [problem] = &problems[..] else {
        panic!("there should be one problem:\n{}", problems.join("\n"));
    };
    problem.clone()
}

// [ARC-20]
#[test]
fn aliases_cannot_grow_without_end() {
    // Once by putting larger and larger types into each other, once only by their number.
    for body in ["B[B[T]]", "(B[T], B[T])"] {
        let mut program = "type A0[T] = (T, T)\n".to_owned();
        for number in 1..40 {
            let body = body.replace('B', &format!("A{}", number - 1));
            writeln!(program, "type A{number}[T] = {body}").unwrap();
        }
        let problems = Project::new(&program).problems();
        assert!(!problems.is_empty());
        let unexpected = problems
            .iter()
            .find(|problem| !problem.contains("[ARC-20]"));
        assert_eq!(unexpected, None);
    }

    let mut program = "type A0 = i32\n".to_owned();
    for number in 1..=100 {
        writeln!(program, "type A{number} = A{}", number - 1).unwrap();
    }
    assert!(
        only_problem(&program)
            .contains("`A0` is an alias of an alias too many times; write the type itself")
    );
}

// [ARC-20]
#[test]
fn a_type_that_an_implementation_chooses_can_stand_for_itself() {
    let program = "trait Source { type Item }
trait Marked: Source {}
impl Marked for i32 {}
impl[T: Marked] Source for T { type Item = T.Item }
type Firsts[S: Source] = { first: Option[S.Item] }
fn make() -> Unit {
  let firsts: Firsts[i32] = Firsts { first: None }
  match firsts.first { Some(_) => (), None => () }
}";
    let problems = Project::new(program).problems();
    assert!(!problems.is_empty());
    let unexpected = problems
        .iter()
        .find(|problem| !problem.contains("[ARC-20]"));
    assert_eq!(unexpected, None);
}

// [ARC-20]
#[test]
fn a_type_with_few_levels_and_many_parts_is_too_large() {
    // Each alias doubles the type. `D14` is the last one that is small enough.
    let mut program = "type D0[T] = (T, T)\n".to_owned();
    for number in 1..=14 {
        writeln!(program, "type D{number}[T] = D{}[(T, T)]", number - 1).unwrap();
    }
    program.push_str("fn f(x: (D14[i32], D14[i32])) -> i32 { 1 }\n");
    assert!(
        only_problem(&program)
            .contains("this type is too large; write a type of your own for a part of it")
    );

    let mut program = "fn f() -> Unit {\n  let x = (1, 1)\n".to_owned();
    for _ in 0..30 {
        program.push_str("  let x = (x, x)\n");
    }
    program.push_str("  let _ = x\n}");
    assert!(only_problem(&program).contains(
        "the type of this code is too large; give parts of it a type of their own, as in `type \
         Part = { ... }`"
    ));
}

// [ARC-20]
#[test]
fn types_cannot_grow_without_end() {
    let mut program = "fn f() -> Unit {\n  let x = (1, 1)\n".to_owned();
    for _ in 0..1000 {
        program.push_str("  let x = (x, x)\n");
    }
    program.push_str("  let _ = x\n}");
    assert!(only_problem(&program).contains(
        "the type of this code is too large; give parts of it a type of their own, as in `type \
         Part = { ... }`"
    ));

    // Two large types that are equal, but not known yet.
    let mut program =
        "fn f() -> Unit {\n  let x = (None, None)\n  let y = (None, None)\n".to_owned();
    for _ in 0..60 {
        program.push_str("  let x = (x, x)\n  let y = (y, y)\n");
    }
    program.push_str("  let _ = if true { x } else { y }\n}");
    let problems = Project::new(&program).problems();
    assert!(!problems.is_empty());
}

// [ARC-20]
#[test]
fn matches_cannot_take_forever() {
    // Finding out whether this covers everything is as hard as any puzzle.
    let count = 40;
    let types = vec!["Bool"; count].join(", ");
    let mut program = format!("fn f(x: ({types})) -> i32 {{\n  match x {{\n");
    for first in 0..count {
        for second in [first + 1, first + 7, first + 19] {
            let mut parts = vec!["_"; count];
            parts[first] = "true";
            parts[second % count] = "false";
            writeln!(program, "    ({}) => 1", parts.join(", ")).unwrap();
        }
    }
    program.push_str("  }\n}");
    let problems = Project::new(&program).problems();
    assert!(!problems.is_empty());
}

#[test]
fn long_programs_are_fine() {
    let sum = vec!["x"; 900].join(" + ");
    let program = format!("fn f(x: i32) -> i32 {{ {sum} }}");
    assert_eq!(Project::new(&program).problems(), Vec::<String>::new());

    let mut program = "type Many =\n".to_owned();
    for number in 0..250 {
        writeln!(program, "  | V{number}(i32)").unwrap();
    }
    program.push_str("fn f(x: Many) -> i32 {\n  match x {\n");
    for number in 0..250 {
        writeln!(program, "    V{number}(n) => n").unwrap();
    }
    program.push_str("  }\n}");
    assert_eq!(Project::new(&program).problems(), Vec::<String>::new());
}

// [ARC-20], [EXP-15]
#[test]
fn a_match_can_have_thousands_of_arms() {
    let count = 4_000;
    let mut program = "type Many =\n".to_owned();
    for number in 0..count {
        writeln!(program, "  | V{number}").unwrap();
    }
    program.push_str("  deriving (Eq)\n");
    let mut names = "fn number(x: Many) -> i32 {\n  match x {\n".to_owned();
    let mut texts = "fn found(x: String) -> i32 {\n  match x {\n".to_owned();
    for number in 0..count {
        writeln!(names, "    V{number} => {number}").unwrap();
        writeln!(
            texts,
            "    \"text {number}\" | \"other {number}\" => {number}"
        )
        .unwrap();
    }
    write!(program, "{names}  }}\n}}\n{texts}    _ => 0\n  }}\n}}\n").unwrap();
    assert_eq!(Project::new(&program).problems(), Vec::<String>::new());

    // An arm that is there twice, and one that is missing, are still found.
    let twice = program.replace("\"text 3999\"", "\"text 7\" | \"other 7\"");
    let twice = twice.replace("\"other 3999\"", "\"text 8\"");
    let problems = Project::new(&twice).problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("this arm never runs"), "{problems:?}");
    let missing = program.replace("    V2000 => 2000\n", "");
    let problems = Project::new(&missing).problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("does not cover `V2000`"),
        "{problems:?}"
    );
}

// [ARC-20]
#[test]
fn patterns_for_lists_cannot_be_endless() {
    let elements = vec!["_"; 50_000].join(", ");
    let program = format!(
        "import std/core/list (List)\n\nfn f(x: List[i32]) -> i32 {{ match x {{ [{elements}] => 1, _ => 2 }} }}"
    );
    let problems = Project::new(&program).problems();
    assert!(problems[0].contains("ARC-20"), "{problems:?}");
}

// [ARC-20]
#[test]
fn looking_for_implementations_ends() {
    let mut program = "
trait Other { fn go(self) -> i32 }
impl Other for i32 { fn go(self) -> i32 { 1 } }
trait T0 { fn go(self) -> i32 }
fn f() -> i32 { let x: i32 = 1; x.go() }
"
    .to_owned();
    for number in 1..=300 {
        let before = number - 1;
        writeln!(program, "trait T{number} {{ }}").unwrap();
        let function = if before == 0 {
            "fn go(self) -> i32 { 2 }"
        } else {
            ""
        };
        writeln!(
            program,
            "impl[T: T{number}] T{before} for T {{ {function} }}"
        )
        .unwrap();
    }
    assert!(only_problem(&program).contains("is too complex"));
}
