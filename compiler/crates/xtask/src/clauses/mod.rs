//! Writes the clauses of `handle` in programs of earlier versions anew. There, `resume(value)` answered, and
//! the value of a clause ended the `handle`. Now the value is the answer, and `stop value` ends it (EFF-12,
//! EFF-13).
//!
//! It works on the text and knows no types, so the compiler has to look at the result. What it cannot decide it
//! lists: a failure in a clause, which went to the code around the `handle` and goes to the caller now, and
//! clauses that do something after `resume`.

mod pieces;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::io::Write;
use std::iter;
use std::ops::Range;

use asterion_syntax::ast::{self, AstNode, Expr, Statement};
use asterion_syntax::{Answers, SyntaxKind, SyntaxNode};

use crate::Result;
use crate::clauses::pieces::Piece;
use crate::files::{Repository, TextFile};

/// Functions that never return, so that a clause that ends with one gives no value.
const ENDING: [&str; 4] = ["panic", "todo", "http.refuse", "Test.fail"];

/// What an operation can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Operation {
    can_fail: bool,
}

/// An operation in a file.
struct Declared {
    file: String,
    operation: Operation,
}

/// The operations of each effect, with the files that declare them.
#[derive(Default)]
struct Operations {
    all: BTreeMap<String, Vec<Declared>>,
}

impl Operations {
    fn add(&mut self, file: &str, root: &SyntaxNode) {
        for effect in root.descendants().filter_map(ast::Effect::cast) {
            let name = effect.name().map(|name| name.text().to_owned());
            let members = effect.members().into_iter();
            let operations = members.flat_map(|members| members.functions());
            for operation in operations {
                let (Some(effect), Some(name)) = (&name, operation.name()) else {
                    continue;
                };
                let known = Operation {
                    can_fail: operation.effects().is_some(),
                };
                let of = self.all.entry(format!("{effect}.{}", name.text()));
                of.or_default().push(Declared {
                    file: file.to_owned(),
                    operation: known,
                });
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
        all.max_by_key(|declared| (declared.file == file, shared(&declared.file)))
            .map(|declared| declared.operation)
    }
}

/// Text in place of other text.
struct New {
    range: Range<usize>,
    text: String,
}

/// Something that a person has to look at.
struct Note {
    at: usize,
    text: String,
}

/// Changes of a text.
#[derive(Default)]
struct Changes {
    all: Vec<New>,
    notes: Vec<Note>,
}

impl Changes {
    fn insert(&mut self, at: usize, text: &str) {
        self.put(at..at, text);
    }

    fn put(&mut self, range: Range<usize>, text: &str) {
        let text = text.to_owned();
        self.all.push(New { range, text });
    }

    fn note(&mut self, at: usize, text: String) {
        self.notes.push(Note { at, text });
    }

    fn apply(mut self, text: &str) -> String {
        self.all.sort_by_key(|new| (new.range.start, new.range.end));
        let mut result = String::new();
        let mut at = 0;
        for New { range, text: new } in self.all {
            result.push_str(text.get(at..range.start).unwrap_or_default());
            result.push_str(&new);
            at = at.max(range.end);
        }
        result.push_str(text.get(at..).unwrap_or_default());
        result
    }
}

pub(crate) fn run(repository: &Repository, folders: &[String], out: &mut impl Write) -> Result<()> {
    let is_wanted = |name: &str| pieces::is_code(name) || pieces::has_end(name, "md");
    let mut texts = Vec::new();
    for folder in folders {
        texts.extend(repository.files_named(folder, &is_wanted)?);
    }
    let mut operations = Operations::default();
    let library = repository.files("stdlib/src", "ast")?;
    for file in library.iter().chain(&texts) {
        for piece in pieces::blocks(&file.path, &file.text)
            .iter()
            .chain(&pieces::whole(file))
        {
            operations.add(&file.path, &piece.parsed());
        }
    }
    for mut file in texts {
        let before = file.text.clone();
        // From the last one to the first, so that the places of the others stay.
        for piece in pieces::blocks(&file.path, &file.text).into_iter().rev() {
            rewrite(&piece, &mut file, &operations, out)?;
        }
        if let Some(piece) = pieces::whole(&file) {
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
    for Note { at, text: note } in &changes.notes {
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
        changes.note(at, format!("nothing declares `{written}`"));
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
    let is_end = |call: &ast::CallExpr| {
        ends.iter().any(|end| end.syntax() == call.syntax()) && !is_before_deferred(call, clause)
    };
    if !resumes.iter().all(is_end) {
        changes.note(at, format!("`{written}` goes on after `resume`"));
        for end in &ends {
            if !comes_after(end.syntax(), clause.syntax(), &resumes) {
                stop(end, changes);
            }
        }
        return;
    }
    note_failures(clause.syntax(), &written, changes);
    for end in &ends {
        if let Expr::CallExpr(call) = end
            && resumes.contains(call)
        {
            answer(call, operation, changes);
        } else {
            stop(end, changes);
        }
    }
    stop_without_else(&body, changes);
}

/// Whether deferred code of the clause runs after the call.
fn is_before_deferred(call: &ast::CallExpr, clause: &ast::Clause) -> bool {
    let around = call.syntax().ancestors();
    let mut blocks = around
        .take_while(|node| node != clause.syntax())
        .filter_map(ast::Block::cast);
    blocks.any(|block| {
        let mut statements = block.statements();
        statements.any(|statement| matches!(statement, Statement::DeferStmt(_)))
    })
}

/// Without an `else`, an `if` that answered in its block ended the `handle` where its condition does not hold.
fn stop_without_else(value: &Expr, changes: &mut Changes) {
    if let Expr::Block(block) = value
        && let Some(Statement::ExprStmt(last)) = block.statements().last()
        && let Some(last) = last.value()
    {
        stop_without_else(&last, changes);
    }
    if let Expr::IfExpr(whole) = value {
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
    if let Expr::MatchExpr(whole) = value {
        let arms = whole.arms().into_iter().flat_map(|arms| arms.arms());
        let bodies = arms.filter_map(|arm| arm.body());
        for body in bodies {
            stop_without_else(&body, changes);
        }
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
            changes.note(at, format!("`{clause}` fails with `{first}`"));
        }
        note_failures(&part, clause, changes);
    }
}

fn answer(call: &ast::CallExpr, operation: Operation, changes: &mut Changes) {
    let answers = if operation.can_fail {
        Answers::Results
    } else {
        Answers::Values
    };
    if let Some(range) = without_unit(call, operation) {
        changes.put(range, "");
        return;
    }
    let found = asterion_syntax::without_resume(call, answers).unwrap_or_default();
    for new in found {
        let range = new.range.start().into()..new.range.end().into();
        changes.put(range, &new.text);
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
            None => changes.put(range, "stop"),
        }
        return;
    }
    let text = value.syntax().text().to_string();
    if text.trim() == "()" {
        changes.put(range, "stop");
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
    let is_raise = |name: &str| {
        let effect = name.strip_suffix(".raise");
        effect.is_some_and(|effect| effect.starts_with("Fail"))
    };
    ENDING.contains(&function) || is_raise(function)
}
