//! What shorthand stands for, and which variable a name means.

use asterion_resolve::{
    Argument, Body, Constructor, Expr, ExprId, Literal, Pattern, PatternId, Statement,
};
use asterion_span::Symbol;

use crate::project::Project;

const FUNCTIONS: &str = "
fn add(left: i32, right: i32) -> i32 { left + right }
";

/// Writes code so that every variable shows its number.
struct Writer<'project> {
    project: &'project Project,
    body: &'project Body,
}

impl Writer<'_> {
    fn text(&self, symbol: Symbol) -> String {
        self.project.symbols.text(symbol)
    }

    fn expr(&self, id: ExprId) -> String {
        let expr = &self.body.expressions[id].content;
        if let Expr::Literal(Literal::Integer { value, .. }) = expr {
            return value.to_string();
        }
        if let Expr::Local(local) = expr {
            return format!("{local:?}");
        }
        if let Expr::Function(item) = expr {
            return self.text(item.name);
        }
        if let Expr::Field { value, name } = expr {
            return format!("{}.{}", self.expr(*value), self.text(*name));
        }
        if let Expr::Element { value, position } = expr {
            return format!("{}.{position}", self.expr(*value));
        }
        if let Expr::Match { value, arms } = expr {
            let arms = arms
                .iter()
                .map(|arm| format!("{} => {}", self.pattern(arm.pattern), self.expr(arm.value)));
            let arms: Vec<_> = arms.collect();
            return format!("match {} {{{}}}", self.expr(*value), arms.join(", "));
        }
        self.call_or_block(expr)
    }

    fn call_or_block(&self, expr: &Expr) -> String {
        if let Expr::Call {
            function,
            arguments,
        } = expr
        {
            return format!("{}({})", self.expr(*function), self.arguments(arguments));
        }
        if let Expr::MethodCall {
            receiver,
            name,
            arguments,
        } = expr
        {
            let (receiver, name) = (self.expr(*receiver), self.text(*name));
            return format!("{receiver}->{name}({})", self.arguments(arguments));
        }
        let Expr::Block { statements, value } = expr else {
            panic!("the tests should not contain {expr:?}");
        };
        let statements = statements.iter().map(|statement| match statement {
            Statement::Let { pattern, value, .. } => {
                format!("{} = {}", self.pattern(*pattern), self.expr(*value))
            }
            Statement::Defer(value) => format!("defer {}", self.expr(*value)),
            Statement::Expression(value) => self.expr(*value),
        });
        let value = value.map(|value| self.expr(value));
        let parts: Vec<_> = statements.chain(value).collect();
        format!("{{{}}}", parts.join("; "))
    }

    fn arguments(&self, arguments: &[Argument]) -> String {
        let arguments = arguments.iter().map(|argument| {
            let label = argument.label.map(|label| self.text(label) + ": ");
            label.unwrap_or_default() + &self.expr(argument.value)
        });
        arguments.collect::<Vec<_>>().join(", ")
    }

    fn pattern(&self, id: PatternId) -> String {
        let pattern = &self.body.patterns[id].content;
        if let Pattern::Variable(local, _) = pattern {
            return format!("{local:?}");
        }
        let Pattern::Or(alternatives) = pattern else {
            panic!("the tests should not contain {pattern:?}");
        };
        let alternatives = alternatives.iter().map(|id| self.pattern(*id));
        alternatives.collect::<Vec<_>>().join(" | ")
    }
}

/// The meaning of `code` in a function with the parameters `a` and `b`, which are #0 and #1.
fn meaning(code: &str) -> String {
    let program = format!("{FUNCTIONS}fn f(a: i32, b: i32) -> i32 {{ {code} }}");
    let project = Project::new(&program);
    assert_eq!(project.problems(), Vec::<String>::new());
    let result = project.results.last().unwrap();
    let body = result.body.as_ref().unwrap();
    let writer = Writer {
        project: &project,
        body,
    };
    let text = writer.expr(body.value);
    let text = text.strip_prefix('{').unwrap();
    text.strip_suffix('}').unwrap().to_owned()
}

// [EXP-10], [EXP-11]
#[test]
fn pipelines_are_calls() {
    assert_eq!(meaning("a |> add(b)"), "add(#0, #1)");
    assert_eq!(meaning("a |> add(b) |> add(1)"), "add(add(#0, #1), 1)");
    assert_eq!(meaning("a |> b.pow"), "#1->pow(#0)");
    // The value is computed before the arguments.
    assert_eq!(meaning("a |> add(b, _)"), "{#2 = #0; add(#1, #2)}");
    assert_eq!(
        meaning("a |> add(right: _, left: b)"),
        "{#2 = #0; add(right: #2, left: #1)}"
    );
}

// [EXP-09], [GRM-18]
#[test]
fn short_forms_are_written_out() {
    assert_eq!(
        meaning("let left = a; add(left:, right: (b))"),
        "#2 = #0; add(left: #2, right: #1)"
    );
}

// [EXP-06], [MOD-24]
#[test]
fn inner_variables_hide_outer_ones() {
    assert_eq!(
        meaning("let a = a; let c = { let a = b; a }; let add = c; add(a)"),
        "#2 = #0; #4 = {#3 = #1; #3}; #5 = #4; #5(#2)"
    );
}

#[test]
fn alternatives_share_their_variables() {
    let text = meaning("match a { c | c => c }");
    assert_eq!(text, "match #0 {#2 | #2 => #2}");
}

// [EXP-41]
#[test]
fn dots_are_fields_or_calls() {
    assert_eq!(meaning("a.b.c.d(b)"), "#0.b.c->d(#1)");
    assert_eq!(meaning("(a.b)(b)"), "#0.b(#1)");
    assert_eq!(meaning("a.0.1.b"), "#0.0.1.b");
    assert_eq!(meaning("add(a, b).c()"), "add(#0, #1)->c()");
}

/// What the name in the last function of `program` creates.
fn constructor(program: &str) -> String {
    let project = Project::new(program);
    assert_eq!(project.problems(), Vec::<String>::new());
    let result = project.results.last().unwrap();
    let body = result.body.as_ref().unwrap();
    let Expr::Block { value, .. } = &body.expressions[body.value].content else {
        panic!("functions should have a block");
    };
    let Expr::Constructor(found) = &body.expressions[value.unwrap()].content else {
        panic!("the test should end with a name");
    };
    match found {
        Constructor::Type(item) => format!("type {}", project.symbols.text(item.name)),
        Constructor::Own(_) => "Self".to_owned(),
        Constructor::Variant { of, .. } => format!("{}.", project.symbols.text(of.name)),
        Constructor::Unqualified { fallback, .. } => {
            let owner = fallback.map(|item| project.symbols.text(item.name));
            format!("expected type, or {owner:?}")
        }
    }
}

#[test]
fn variants_without_their_type() {
    let status = "type Status = | Open\n";
    let order = "//! file: order\npub type Status = | Open\n//! file: main\nimport order\n";
    for (program, expected) in [
        (
            format!("{status}fn f() -> Status {{ Open }}"),
            "expected type, or Some(\"Status\")",
        ),
        (
            format!("{status}fn f() -> Status {{ Status.Open }}"),
            "Status.",
        ),
        (
            format!("{status}type Door = | Open\nfn f() -> Status {{ Open }}"),
            "expected type, or None",
        ),
        (
            format!("{status}type Open = {{ x: i32 }}\nfn f() -> Open {{ Open }}"),
            "type Open",
        ),
        (
            format!("{order}fn f() -> order.Status {{ Open }}"),
            "expected type, or None",
        ),
        (
            format!("{order}fn f() -> order.Status {{ order.Status.Open }}"),
            "Status.",
        ),
        (
            "fn f() -> Option[i32] { None }".to_owned(),
            "expected type, or Some(\"Option\")",
        ),
        (
            "fn f() -> List[i32] { Empty }".to_owned(),
            "expected type, or None",
        ),
    ] {
        assert_eq!(constructor(&program), expected, "{program}");
    }
}
