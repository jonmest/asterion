//! The documentation of many modules on one page of Markdown, as `docs/4-library.md` is.

use std::fmt::Write;

use crate::modules::{Item, Kind, Module};

/// All modules after `start`, which has the heading of the page.
#[must_use]
pub fn page(start: &str, modules: &[Module]) -> String {
    let mut out = start.to_owned();
    for module in modules {
        let heading = match &*module.path {
            "prelude" => "The prelude: what needs no import".to_owned(),
            path => format!("`{path}`"),
        };
        write!(out, "\n## {heading}\n").ok();
        if !module.about.is_empty() {
            writeln!(out, "{}", module.about).ok();
        }
        if let Some(place) = &module.place {
            write!(out, "\n{place}\n").ok();
        }
        for group in module.groups() {
            write!(out, "\n### {}\n", group.heading).ok();
            if !group.text.is_empty() {
                write!(out, "\n{}\n", group.text).ok();
            }
            add_items(&mut out, &group.items);
        }
        let others: Vec<_> = module.others().collect();
        if !others.is_empty() && others.len() < module.items.len() {
            out.push_str("\n### More\n");
        }
        add_items(&mut out, &others);
    }
    out
}

/// Adds declarations: first those that are shown without code, and then types and functions.
fn add_items(out: &mut String, items: &[&Item]) {
    let of = |kinds: &[Kind]| -> Vec<&Item> {
        let items = items.iter().copied();
        items.filter(|item| kinds.contains(&item.kind)).collect()
    };
    let without_code = of(&[Kind::Opaque, Kind::Value]);
    if !without_code.is_empty() {
        let lines: Vec<_> = without_code.into_iter().map(as_line).collect();
        write!(out, "\n{}\n", lines.join("\n")).ok();
    }
    for kinds in [
        &[Kind::Type, Kind::Effect, Kind::Trait][..],
        &[Kind::Function],
    ] {
        let items = of(kinds);
        if !items.is_empty() {
            let code: Vec<_> = items.into_iter().map(with_comment).collect();
            write!(out, "\n```ml\n{}\n```\n", code.join("\n\n")).ok();
        }
    }
}

/// An opaque type or a value as an item of a list, as what they are made of is not shown.
fn as_line(item: &Item) -> String {
    let (word, what) = match item.kind {
        Kind::Value => ("let ", "a value"),
        Kind::Type | Kind::Opaque | Kind::Effect | Kind::Trait | Kind::Function => {
            let is_opaque = item.code.contains("opaque ");
            let what = if is_opaque {
                "an opaque type"
            } else {
                "a built-in type"
            };
            ("type ", what)
        }
    };
    // The name with its parameters, such as `Map[K, V]`, or with its type.
    let name = item.code.split_once(word);
    let name = name.map_or(&*item.code, |(_, name)| name);
    let words: Vec<_> = item.comment.split_whitespace().collect();
    let mut line = format!("- `{name}`, {what}. {}", words.join(" "));
    if !item.traits.is_empty() {
        let quoted: Vec<_> = item.traits.iter().map(|name| format!("`{name}`")).collect();
        write!(line, " Traits: {}.", quoted.join(", ")).ok();
    }
    line
}

/// A declaration with its comment, and with its traits after it.
fn with_comment(item: &Item) -> String {
    let mut out = String::new();
    for line in item.comment.lines() {
        writeln!(out, "{}", format!("/// {line}").trim_end()).ok();
    }
    out.push_str(&item.code);
    if !item.traits.is_empty() {
        write!(out, "\n// Traits: {}", item.traits.join(", ")).ok();
    }
    out
}
