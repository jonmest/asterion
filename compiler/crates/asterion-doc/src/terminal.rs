//! Documentation as text for a terminal (CMD-06).

use std::fmt::Write;

use crate::modules::{self, Item, Kind, Module};
use crate::search::Found;

/// How long a line of a list may be.
const WIDEST: usize = 100;

/// Each module with what it is for.
#[must_use]
pub fn modules(modules: &[Module]) -> String {
    let modules: Vec<_> = modules.iter().map(Found::Module).collect();
    list(&modules)
}

/// Each thing that was found on a line with the start of its comment.
#[must_use]
pub fn list(all: &[Found<'_>]) -> String {
    let rows = all.iter().map(|found| (found.name(), found.comment()));
    let rows: Vec<_> = rows.collect();
    let width = rows.iter().map(|(name, _)| name.len()).max();
    let width = width.unwrap_or_default().min(WIDEST / 3);
    let mut out = String::new();
    for (name, comment) in rows {
        let text = plain(&modules::summary(comment));
        let text = shortened(&text, WIDEST.saturating_sub(width.max(name.len()) + 2));
        writeln!(out, "{}", format!("{name:width$}  {text}").trim_end()).ok();
    }
    out
}

/// Everything that is known of one thing.
#[must_use]
pub fn page(found: &Found<'_>) -> String {
    let mut out = String::new();
    let module = found.module();
    let place = module.place.iter().map(|place| format!("  {place}"));
    let place = plain(&place.collect::<String>());
    match found {
        Found::Module(module) => {
            writeln!(out, "{}{place}", module.path).ok();
            add_text(&mut out, &module.about);
            for section in module.sections() {
                write!(out, "\n{}\n", section.heading).ok();
                add_text(&mut out, &section.text);
                if !section.text.is_empty() {
                    out.push('\n');
                }
                add_items(&mut out, module, section.items);
            }
        }
        Found::Item(module, item) => {
            write!(out, "{}{place}\n\n{}\n", module.path, item.code).ok();
            add_text(&mut out, &item.comment);
            let functions = module.functions_of(item);
            // The first paragraph says what the type is, as its own comment does.
            let more = functions
                .iter()
                .filter_map(|group| group.text.split_once("\n\n"));
            for (_, more) in more {
                add_text(&mut out, more);
            }
            if !item.traits.is_empty() {
                write!(out, "\nTraits: {}\n", item.traits.join(", ")).ok();
            }
            if let Some(functions) = functions {
                write!(out, "\nFunctions\n").ok();
                add_items(&mut out, module, functions.items);
            }
        }
        Found::Member(module, item, member) => {
            let is_effect = item.kind == Kind::Effect;
            let kind = if is_effect { "effect" } else { "trait" };
            let (path, name) = (&module.path, &item.name);
            write!(out, "{path}, {kind} {name}{place}\n\n{}\n", member.code).ok();
            add_text(&mut out, &member.comment);
        }
    }
    out
}

/// Adds a line for each declaration.
fn add_items(out: &mut String, module: &Module, items: Vec<&Item>) {
    let items = items.into_iter().map(|item| Found::Item(module, item));
    let items: Vec<_> = items.collect();
    out.push_str(&indented(&list(&items), "  "));
}

/// Adds a comment after an empty line, if there is one. Its code is indented instead of marked.
fn add_text(out: &mut String, comment: &str) {
    if comment.trim().is_empty() {
        return;
    }
    out.push('\n');
    let mut is_code = false;
    for line in comment.lines() {
        if line.trim_start().starts_with("```") {
            is_code = !is_code;
        } else if is_code {
            writeln!(out, "{}", format!("    {line}").trim_end()).ok();
        } else {
            writeln!(out, "{}", plain(line)).ok();
        }
    }
}

/// Text without the marks for bold words, which only get in the way.
fn plain(text: &str) -> String {
    text.replace("**", "")
}

fn indented(text: &str, indent: &str) -> String {
    let lines = text.lines().map(|line| format!("{indent}{line}\n"));
    lines.collect()
}

/// Text that is not longer than `width`, with `...` at the end if something is missing.
fn shortened(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_owned();
    }
    let kept: String = text.chars().take(width.saturating_sub(3)).collect();
    let kept = kept.rsplit_once(' ').map_or(&*kept, |(kept, _)| kept);
    format!("{kept}...")
}
