//! Making whole programs from the blocks of a document.

use std::fmt::Write;
use std::mem;

use asterion_compile::asterion_syntax::{self, Entry, SyntaxKind, SyntaxNode};

use super::blocks::Block;

/// What happens to a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Use {
    /// Its statements and its tests run.
    Test,
    Compile,
    /// It compiles, with a warning that the document talks about.
    Warned,
    /// It has a mistake against `rule`, and its message has these lines.
    Wrong {
        rule: String,
        message: Vec<String>,
    },
}

/// The code of a block together with the code that it goes on from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Program {
    /// The first line of the block that it ends with.
    pub(super) line: usize,
    pub(super) code: String,
    pub(super) used: Use,
    has_statements: bool,
}

impl Program {
    /// The program as a module of a package whose tests run. Without tests or values, it becomes an example
    /// in a comment, which `asterion test` compiles and runs (CMD-05). Functions that a document shows
    /// without a use have no warning there.
    pub(super) fn as_module(&self) -> String {
        let belongs_to_a_module =
            |line: &str| line.starts_with("test \"") || line.starts_with("let ");
        let is_module = self.code.lines().any(belongs_to_a_module);
        if !self.has_statements && (is_module || self.code.contains("/// ```")) {
            return self.code.clone();
        }
        let mut out = String::from("/// ```ml\n");
        for line in self.code.lines() {
            writeln!(out, "/// {line}").unwrap();
        }
        out.push_str("/// ```\n\n");
        out
    }
}

/// The parts of a program in the order in which a file has them.
#[derive(Debug, Clone, Default)]
struct Parts {
    imports: Vec<String>,
    declarations: String,
    statements: String,
}

impl Parts {
    /// Puts more code behind the code that is there.
    fn add(&mut self, code: &str) {
        let code = &format!("{}\n", code.trim_end());
        let parsed = asterion_syntax::parse_as(Entry::Fragment, code);
        let nodes: Vec<_> = parsed.syntax().children().collect();
        // Beside functions, and without another statement, a `let` is a value of the module.
        let is_module = nodes.iter().any(|node| node.kind() == SyntaxKind::Fn)
            && nodes
                .iter()
                .all(|node| is_declaration(node) || is_let(node));
        let mut from = 0;
        for node in &nodes {
            let end = usize::from(node.text_range().end());
            // A comment after the code belongs to it, as does one above.
            let rest = code.get(end..).unwrap_or_default();
            let end = end + rest.find('\n').map_or(rest.len(), |at| at + 1);
            let end = end.max(from);
            let text = code.get(from..end).unwrap_or_default();
            from = end;
            if node.kind() == SyntaxKind::Import {
                let import = text.trim().to_owned();
                if !self.imports.contains(&import) {
                    self.imports.push(import);
                }
            } else if is_declaration(node) || is_module {
                self.declarations.push_str(text);
            } else {
                self.statements.push_str(text);
            }
        }
        if nodes.is_empty() {
            self.statements.push_str(code);
        }
    }

    fn code(&self, statements: &str) -> String {
        let imports = self.imports.join("\n");
        format!("{imports}\n\n{}\n{statements}", self.declarations)
    }
}

fn is_let(node: &SyntaxNode) -> bool {
    [SyntaxKind::LetStmt, SyntaxKind::Const].contains(&node.kind())
}

fn is_declaration(node: &SyntaxNode) -> bool {
    [
        SyntaxKind::Import,
        SyntaxKind::Fn,
        SyntaxKind::TypeDecl,
        SyntaxKind::Trait,
        SyntaxKind::Effect,
        SyntaxKind::Impl,
        SyntaxKind::Extern,
        SyntaxKind::Test,
    ]
    .contains(&node.kind())
}

/// The programs of a document. A block that another one goes on from is a part of that one.
pub(super) fn find(blocks: &[Block]) -> Vec<Program> {
    let mut found: Vec<Program> = Vec::new();
    let mut parts = Parts::default();
    for (place, block) in blocks.iter().enumerate() {
        let is_elsewhere = block.mark("file").or(block.mark("from")).is_some();
        if block.language != "ml" || is_elsewhere {
            continue;
        }
        let goes_on = block.has_mark("goes on");
        let before = if goes_on {
            parts.clone()
        } else {
            mem::take(&mut parts)
        };
        if !goes_on {
            parts = Parts::default();
        }
        for hidden in block
            .marks
            .iter()
            .filter_map(|mark| mark.strip_prefix("with\n"))
        {
            parts.add(hidden);
        }
        parts.add(&block.code);
        let used = used(block, blocks.get(place + 1), &parts);
        let statements = match used {
            Use::Test => with_checks(&parts.statements),
            Use::Compile | Use::Warned | Use::Wrong { .. } => parts.statements.clone(),
        };
        let program = Program {
            line: block.line,
            code: parts.code(&statements),
            has_statements: !parts.statements.is_empty(),
            used,
        };
        if let Use::Wrong { .. } = program.used {
            // Nothing goes on from a mistake.
            parts = before;
        } else if goes_on {
            let is_right = |program: &Program| !matches!(program.used, Use::Wrong { .. });
            if let Some(last) = found.iter().rposition(is_right) {
                found.remove(last);
            }
        }
        found.push(program);
    }
    found
}

fn used(block: &Block, next: Option<&Block>, parts: &Parts) -> Use {
    if let Some(rule) = block.mark("wrong") {
        let shown = next.filter(|next| next.code.starts_with("error"));
        let lines = shown.into_iter().flat_map(|next| next.code.lines());
        let lines = lines.map(str::trim_start);
        let said = lines.filter(|line| line.starts_with("error") || line.starts_with("= "));
        return Use::Wrong {
            rule: rule.to_owned(),
            message: said.map(str::to_owned).collect(),
        };
    }
    let has_main = parts
        .declarations
        .lines()
        .any(|line| line.starts_with("fn main("));
    if block.has_mark("warns") {
        Use::Warned
    } else if has_main || block.has_mark("not run") {
        Use::Compile
    } else {
        Use::Test
    }
}

/// Turns `items.len()   // 3` into a check that the text of the value for developers is `3`.
fn with_checks(statements: &str) -> String {
    let is_code = |line: &str| {
        let begins = [
            "let ", "for ", "while ", "if ", "with ", "//", " ", "}", "assert(",
        ];
        !begins.iter().any(|begin| line.starts_with(begin))
    };
    let mut out = String::new();
    for line in statements.lines() {
        match line.split_once("   // ").filter(|_| is_code(line)) {
            Some((code, value)) => {
                let code = code.trim_end();
                let value = value.replace('\\', "\\\\").replace('"', "\\\"");
                writeln!(out, "assert(({code}).debug() == \"{value}\")").unwrap();
            }
            None => writeln!(out, "{line}").unwrap(),
        }
    }
    out
}

// [GRD-19]
#[test]
fn a_value_beside_an_expression_is_checked() {
    let statements = "let a = 1   // one\na + 1   // 2\n\"b\"   // \"b\"\n";
    let expected = "let a = 1   // one\nassert((a + 1).debug() == \"2\")\nassert((\"b\").debug() == \"\\\"b\\\"\")\n";
    assert_eq!(with_checks(statements), expected);
}

// [GRD-19]
#[test]
fn a_block_goes_on_from_the_one_before_it() {
    let block = |line, code: &str, marks: &[&str]| Block {
        line,
        language: "ml".to_owned(),
        code: code.to_owned(),
        marks: marks.iter().map(|&mark| mark.to_owned()).collect(),
    };
    let blocks = [
        block(1, "import std/core/list\nfn f() -> i32 { 1 }\nf()\n", &[]),
        block(5, "f(2)\n", &["goes on", "wrong: EXP-08"]),
        block(
            9,
            "import std/core/list\nfn g() -> i32 { 2 }\ng()\n",
            &["goes on"],
        ),
        block(12, "fn main() {}\n", &[]),
    ];
    let found = find(&blocks);
    let lines: Vec<_> = found.iter().map(|program| program.line).collect();
    assert_eq!(lines, [5, 9, 12]);
    assert_eq!(
        found[1].code,
        "import std/core/list\n\nfn f() -> i32 { 1 }\nfn g() -> i32 { 2 }\n\nf()\ng()\n"
    );
    assert_eq!(found[2].used, Use::Compile);
}
