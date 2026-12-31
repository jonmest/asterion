//! Writes the clauses of `handle` in programs of earlier versions anew. There, `resume(value)` answered, and
//! the value of a clause ended the `handle`. Now the value is the answer, and `stop value` ends it (EFF-12,
//! EFF-13).
//!
//! It works on the text and knows no types, so the compiler has to look at the result. What it cannot decide it
//! lists: a failure in a clause, which went to the code around the `handle` and goes to the caller now, and
//! clauses that do something after `resume`.

use std::collections::BTreeMap;
use std::io::Write;
use std::iter;
use std::ops::Range;

use asterion_syntax::ast::{self, AstNode, Expr, Statement};
use asterion_syntax::{Entry, SyntaxKind, SyntaxNode};

use crate::Result;
use crate::files::{Repository, TextFile};

/// Functions that never return, so that a clause that ends with one gives no value.
const ENDING: [&str; 4] = ["panic", "todo", "http.refuse", "Test.fail"];

/// What an operation can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Operation {
    can_fail: bool,
    is_never: bool,
}

/// The operations of each effect, with the files that declare them.
#[derive(Default)]
struct Operations {
    all: BTreeMap<String, Vec<(String, Operation)>>,
}

impl Operations {
    fn add(&mut self, file: &str, root: &SyntaxNode) {
        for effect in root.descendants().filter_map(ast::Effect::cast) {
            let name = effect.name().map(|name| name.text().to_owned());
            let members = effect.members().into_iter();
            for operation in members.flat_map(|members| members.functions()) {
                let (Some(effect), Some(name)) = (&name, operation.name()) else {
                    continue;
                };
                let result = operation.return_type();
                let result = result.map(|ty| ty.syntax().text().to_string());
                let known = Operation {
                    can_fail: operation.effects().is_some(),
                    is_never: result.as_deref().map(str::trim) == Some("Never"),
                };
                let of = self.all.entry(format!("{effect}.{}", name.text()));
                of.or_default().push((file.to_owned(), known));
            }
        }
    }

    /// The operation of a clause in `file`: that of the file itself, or else of the nearest one.
    fn find(&self, file: &str, name: &str) -> Option<Operation> {
        let shared = |other: &str| {
            let same = file.split('/').zip(other.split('/'));
            same.take_while(|(one, other)| one == other).count()
        };
        let all = self.all.get(name)?.iter();
        all.max_by_key(|(other, _)| (other == file, shared(other)))
            .map(|(_, operation)| *operation)
    }
}

/// Changes of a text.
#[derive(Default)]
struct Changes {
    all: Vec<(Range<usize>, String)>,
    notes: Vec<(usize, String)>,
}

impl Changes {
    fn insert(&mut self, at: usize, text: &str) {
        self.all.push((at..at, text.to_owned()));
    }

    fn apply(mut self, text: &str) -> String {
        self.all.sort_by_key(|(range, _)| (range.start, range.end));
        let mut result = String::new();
        let mut at = 0;
        for (range, new) in self.all {
            result.push_str(text.get(at..range.start).unwrap_or_default());
            result.push_str(&new);
            at = at.max(range.end);
        }
        result.push_str(text.get(at..).unwrap_or_default());
        result
    }
}

pub(crate) fn run(repository: &Repository, folders: &[String], out: &mut impl Write) -> Result<()> {
    let is_wanted = |name: &str| name.ends_with(".ast") || name.ends_with(".md");
    let mut texts = Vec::new();
    for folder in folders {
        texts.extend(repository.files_named(folder, &is_wanted)?);
    }
    let mut operations = Operations::default();
    let library = repository.files("stdlib/src", "ast")?;
    for file in library.iter().chain(&texts) {
        for piece in blocks(&file.path, &file.text).iter().chain(&whole(file)) {
            operations.add(&file.path, &piece.parsed());
        }
    }
    for mut file in texts {
        let before = file.text.clone();
        // From the last one to the first, so that the places of the others stay.
        for piece in blocks(&file.path, &file.text).into_iter().rev() {
            rewrite(&piece, &mut file, &operations, out)?;
        }
        if let Some(piece) = whole(&file) {
            rewrite(&piece, &mut file, &operations, out)?;
        }
        if file.text != before {
            repository.write(&file.path, &file.text)?;
        }
    }
    Ok(())
}

/// Writes the clauses in a piece of a file anew, and lists what a person has to look at.
fn rewrite(
    piece: &Piece,
    file: &mut TextFile,
    operations: &Operations,
    out: &mut impl Write,
) -> Result<()> {
    let mut changes = Changes::default();
    let root = piece.parsed();
    for clause in root.descendants().filter_map(ast::Clause::cast) {
        convert(&clause, &file.path, operations, &mut changes);
    }
    for (at, note) in &changes.notes {
        let before = piece.code.get(..*at).unwrap_or_default();
        let line = piece.first_line + before.matches('\n').count();
        writeln!(out, "{}:{line}: {note}", file.path)?;
    }
    if !changes.all.is_empty() {
        let new = changes.apply(&piece.code);
        file.text
            .replace_range(piece.range.clone(), &piece.written(&new));
    }
    Ok(())
}

/// Code in a file: all of it, or a block in its documentation.
struct Piece {
    entry: Entry,
    range: Range<usize>,
    /// What each line begins with.
    margin: String,
    code: String,
    first_line: usize,
}

impl Piece {
    fn parsed(&self) -> SyntaxNode {
        asterion_syntax::parse_as(self.entry, &self.code).syntax()
    }

    fn written(&self, code: &str) -> String {
        if self.margin.is_empty() {
            return code.to_owned();
        }
        let lines = code.lines().map(|line| {
            let line = format!("{}{line}", self.margin);
            line.trim_end().to_owned() + "\n"
        });
        lines.collect()
    }
}

/// The code of a file of code.
fn whole(file: &TextFile) -> Option<Piece> {
    file.path.ends_with(".ast").then(|| Piece {
        entry: Entry::File,
        range: 0..file.text.len(),
        margin: String::new(),
        code: file.text.clone(),
        first_line: 1,
    })
}

/// The blocks of code in documentation.
fn blocks(path: &str, text: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let is_code = path.ends_with(".ast");
    let mut at = 0;
    let mut open: Option<Piece> = None;
    for (number, line) in text.split_inclusive('\n').enumerate() {
        let start = at;
        at += line.len();
        let trimmed = line.trim_start().trim_start_matches("///").trim();
        if let Some(mut piece) = open.take() {
            if trimmed == "```" {
                piece.range.end = start;
                pieces.push(piece);
                continue;
            }
            let bare = line.strip_prefix(&piece.margin);
            piece.code.push_str(bare.unwrap_or("\n"));
            open = Some(piece);
        } else if trimmed == "```ml" && (!is_code || line.trim_start().starts_with("///")) {
            let margin = line.split("```").next().unwrap_or_default();
            open = Some(Piece {
                entry: Entry::Fragment,
                range: at..at,
                margin: margin.to_owned(),
                code: String::new(),
                first_line: number + 2,
            });
        }
    }
    pieces
}

fn convert(clause: &ast::Clause, file: &str, operations: &Operations, changes: &mut Changes) {
    let Some(name) = clause.operation() else {
        return;
    };
    let effect = clause.effect().and_then(|effect| effect.name());
    let effect = effect.and_then(|effect| effect.name());
    let effect = effect
        .map(|effect| effect.text().to_owned())
        .unwrap_or_default();
    let written = format!("{effect}.{}", name.text());
    let at = usize::from(name.text_range().start());
    let Some(operation) = operations.find(file, &written) else {
        changes
            .notes
            .push((at, format!("nothing declares `{written}`")));
        return;
    };
    if let Some(assignment) = clause.assignment() {
        if let Some(range) = asterion_syntax::code_range(assignment.syntax()) {
            changes.insert(range.start().into(), "{ ");
            changes.insert(range.end().into(), "; stop }");
        }
        return;
    }
    let Some(body) = clause.body() else { return };
    let mut resumes = Vec::new();
    find_resumes(clause.syntax(), &mut resumes);
    if resumes.is_empty() {
        stop(&body, changes);
        return;
    }
    let ends = asterion_syntax::last_values(&body);
    let is_end = |call: &ast::CallExpr| ends.iter().any(|end| end.syntax() == call.syntax());
    if !resumes.iter().all(is_end) {
        changes
            .notes
            .push((at, format!("`{written}` goes on after `resume`")));
        for end in &ends {
            if !comes_after(end.syntax(), clause.syntax(), &resumes) {
                stop(end, changes);
            }
        }
        return;
    }
    note_failures(clause.syntax(), &written, changes);
    for end in &ends {
        match end {
            Expr::CallExpr(call) if resumes.contains(call) => {
                answer(call, operation, changes);
            }
            _ => stop(end, changes),
        }
    }
    stop_without_else(&body, changes);
}

/// Without an `else`, an `if` that answered in its block ended the `handle` where its condition does not hold.
fn stop_without_else(value: &Expr, changes: &mut Changes) {
    match value {
        Expr::Block(block) => {
            if let Some(Statement::ExprStmt(last)) = block.statements().last()
                && let Some(last) = last.value()
            {
                stop_without_else(&last, changes);
            }
        }
        Expr::IfExpr(whole) => {
            let other = whole.else_if().map(Expr::IfExpr);
            let other = other.or_else(|| whole.else_block().map(Expr::Block));
            if let Some(then) = whole.then_block() {
                stop_without_else(&Expr::Block(then), changes);
            }
            if let Some(other) = other {
                stop_without_else(&other, changes);
            } else if let Some(range) = asterion_syntax::code_range(whole.syntax()) {
                changes.insert(range.end().into(), " else { stop }");
            }
        }
        Expr::MatchExpr(whole) => {
            let arms = whole.arms().into_iter().flat_map(|arms| arms.arms());
            for body in arms.filter_map(|arm| arm.body()) {
                stop_without_else(&body, changes);
            }
        }
        _ => {}
    }
}

/// Whether one of the calls is in `end`, or in what runs before it.
fn comes_after(end: &SyntaxNode, clause: &SyntaxNode, calls: &[ast::CallExpr]) -> bool {
    let is_in = |node: &SyntaxNode| {
        let mut calls = calls.iter();
        calls.any(|call| node.text_range().contains_range(call.syntax().text_range()))
    };
    let mut around = end.ancestors().take_while(|node| node != clause);
    is_in(end)
        || around.any(|node| {
            let is_branch = matches!(node.kind(), SyntaxKind::MatchArm);
            let mut before = iter::successors(node.prev_sibling(), SyntaxNode::prev_sibling);
            !is_branch && before.any(|node| node.kind() != SyntaxKind::Block && is_in(&node))
        })
}

/// The calls of the `resume` of a clause.
fn find_resumes(node: &SyntaxNode, found: &mut Vec<ast::CallExpr>) {
    for part in node.children() {
        if part.kind() == SyntaxKind::Clause {
            continue;
        }
        if let Some(call) = ast::CallExpr::cast(part.clone()) {
            let function = call.function();
            let mut tokens = function
                .iter()
                .flat_map(|function| asterion_syntax::child_tokens(function.syntax()));
            if tokens.any(|token| token.kind() == SyntaxKind::ResumeKw) {
                found.push(call);
            }
        }
        find_resumes(&part, found);
    }
}

/// Lists where a clause fails, and not only code in it.
fn note_failures(node: &SyntaxNode, clause: &str, changes: &mut Changes) {
    for part in node.children() {
        let is_other = matches!(
            part.kind(),
            SyntaxKind::Clause | SyntaxKind::ClosureExpr | SyntaxKind::BlockArg
        );
        if is_other {
            continue;
        }
        let text = part.text().to_string();
        let is_raise =
            part.kind() == SyntaxKind::CallExpr && text.trim().starts_with("Fail.raise(");
        if part.kind() == SyntaxKind::QuestionExpr || is_raise {
            let at = usize::from(part.text_range().start());
            let first = text.trim().lines().next().unwrap_or_default().to_owned();
            changes
                .notes
                .push((at, format!("`{clause}` fails with `{first}`")));
        }
        note_failures(&part, clause, changes);
    }
}

fn answer(call: &ast::CallExpr, operation: Operation, changes: &mut Changes) {
    if let Some(range) = without_unit(call, operation) {
        changes.all.push((range, String::new()));
        return;
    }
    let found = asterion_syntax::without_resume(call, operation.can_fail).unwrap_or_default();
    for (range, text) in found {
        changes
            .all
            .push((range.start().into()..range.end().into(), text));
    }
}

/// Where `resume(())` stands, with what is before it, if a block goes on to it from another statement. Such a
/// block gives `()` without it.
fn without_unit(call: &ast::CallExpr, operation: Operation) -> Option<Range<usize>> {
    let argument = call.arguments()?.arguments().next()?.value()?;
    let argument = argument.syntax().text().to_string();
    let unit = if operation.can_fail { "Ok(())" } else { "()" };
    if argument.trim() != unit {
        return None;
    }
    let statement = call.syntax().parent()?;
    let before = statement.prev_sibling().and_then(Statement::cast)?;
    let start = asterion_syntax::code_range(before.syntax())?.end();
    let end = asterion_syntax::code_range(call.syntax())?;
    let between = statement.parent()?.text().to_string();
    let offset = statement.parent()?.text_range().start();
    let gap = between.get(usize::from(start - offset)..usize::from(end.start() - offset))?;
    let start = if gap.contains("//") {
        end.start()
    } else {
        start
    };
    Some(start.into()..end.end().into())
}

/// Puts a `stop` before the value of a clause that ends the `handle`.
fn stop(value: &Expr, changes: &mut Changes) {
    let Some(range) = asterion_syntax::code_range(value.syntax()) else {
        return;
    };
    let range: Range<usize> = range.start().into()..range.end().into();
    if let Expr::Block(block) = value {
        match block.statements().last() {
            Some(Statement::ExprStmt(last)) if last.value().is_some() => {
                if let Some(last) = last.value() {
                    stop(&last, changes);
                }
            }
            Some(last) => {
                if let Some(last) = asterion_syntax::code_range(last.syntax()) {
                    let is_one_line = !value.syntax().text().to_string().trim().contains('\n');
                    let stop = if is_one_line { "; stop" } else { "\nstop" };
                    changes.insert(last.end().into(), stop);
                }
            }
            None => changes.all.push((range, "stop".to_owned())),
        }
        return;
    }
    let text = value.syntax().text().to_string();
    if text.trim() == "()" {
        changes.all.push((range, "stop".to_owned()));
        return;
    }
    let ends = asterion_syntax::last_values(value);
    if ends.iter().all(never_ends) {
        return;
    }
    changes.insert(range.start, "stop ");
}

fn never_ends(value: &Expr) -> bool {
    let Expr::CallExpr(call) = value else {
        return matches!(value, Expr::ReturnExpr(_));
    };
    let function = call.function().map(|name| name.syntax().text().to_string());
    let function = function.unwrap_or_default();
    let function = function.trim();
    ENDING.contains(&function) || function.starts_with("Fail") && function.ends_with(".raise")
}

#[cfg(test)]
mod tests {
    use super::{Operations, rewrite, whole};
    use crate::files::TextFile;

    const EFFECT: &str = "effect Stock {
  fn left(item: String) -> i32
  fn take(item: String) -> i32 does Fail[String]
  fn note(text: String) -> Unit
}
";

    /// The clauses of a `handle` after the rewriting, and what was listed.
    fn rewritten(clauses: &str) -> (String, String) {
        let text =
            |clauses: &str| format!("{EFFECT}\nfn f() -> i32 {{ handle g() {{ {clauses} }} }}\n");
        let mut file = TextFile {
            path: "a.ast".to_owned(),
            text: text(clauses),
        };
        let piece = whole(&file).unwrap();
        let mut operations = Operations::default();
        operations.add("a.ast", &piece.parsed());
        let fail = "effect Fail[X] {\n  fn raise(error: X) -> Never\n}\n";
        operations.add("fail.ast", &asterion_syntax::parse(fail).syntax());
        let mut out = Vec::new();
        rewrite(&piece, &mut file, &operations, &mut out).unwrap();
        let start = text("").len() - " } }\n".len() - 1;
        let end = file.text.len() - " } }\n".len();
        let clauses = file.text.get(start..end).unwrap().trim().to_owned();
        (clauses, String::from_utf8(out).unwrap())
    }

    #[test]
    fn a_clause_that_ends_with_resume_keeps_the_value() {
        let same = [
            ("Stock.left(_) => resume(1)", "Stock.left(_) => 1"),
            ("Stock.take(_) => resume(Ok(1))", "Stock.take(_) => 1"),
            (
                "Stock.take(_) => resume(Err(\"no\"))",
                "Stock.take(_) => Fail.raise(\"no\")",
            ),
            ("Stock.take(a) => resume(h(a))", "Stock.take(a) => h(a)?"),
            (
                "Stock.take(a) => resume(if a { Ok(1) } else { h(a) })",
                "Stock.take(a) => if a { 1 } else { h(a)? }",
            ),
            (
                "Stock.take(a) => resume(attempt { h(a)? + 1 })",
                "Stock.take(a) => { h(a)? + 1 }",
            ),
            (
                "Stock.note(a) => { print_line(a); resume(()) }",
                "Stock.note(a) => { print_line(a) }",
            ),
        ];
        for (before, after) in same {
            assert_eq!(rewritten(before), (after.to_owned(), String::new()));
        }
    }

    #[test]
    fn a_clause_without_resume_ends_the_handle() {
        let same = [
            ("Fail.raise(_) => 0", "Fail.raise(_) => stop 0"),
            ("Stock.note(_) => ()", "Stock.note(_) => stop"),
            (
                "Stock.left(_) => panic(\"no\")",
                "Stock.left(_) => panic(\"no\")",
            ),
            (
                "Stock.left(a) => if a { resume(1) } else { 2 }",
                "Stock.left(a) => if a { 1 } else { stop 2 }",
            ),
            (
                "Stock.left(a) => { h(a); 2 }",
                "Stock.left(a) => { h(a); stop 2 }",
            ),
            (
                "Stock.left(a) => if a { resume(1) }",
                "Stock.left(a) => if a { 1 } else { stop }",
            ),
        ];
        for (before, after) in same {
            let (found, notes) = rewritten(before);
            assert_eq!(found, after);
            assert_eq!(notes, "");
        }
    }

    #[test]
    fn what_a_person_has_to_look_at_is_listed() {
        let goes_on = "Stock.left(a) => if a { resume(1) + 1 } else { 2 }";
        let (found, notes) = rewritten(goes_on);
        assert_eq!(
            found,
            "Stock.left(a) => if a { resume(1) + 1 } else { stop 2 }"
        );
        assert_eq!(notes, "a.ast:7: `Stock.left` goes on after `resume`\n");
        let (_, notes) = rewritten("Stock.left(a) => { let b = h(a)?; resume(b) }");
        assert_eq!(notes, "a.ast:7: `Stock.left` fails with `h(a)?`\n");
    }
}
