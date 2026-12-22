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
        let of = |kinds: &[Kind]| -> Vec<&Item> {
            let items = module.items.iter();
            items.filter(|item| kinds.contains(&item.kind)).collect()
        };
        let opaque = of(&[Kind::Opaque]);
        if !opaque.is_empty() {
            let lines: Vec<_> = opaque.into_iter().map(opaque_line).collect();
            write!(out, "\n{}\n", lines.join("\n")).ok();
        }
        for kinds in [
            &[Kind::Type, Kind::Effect, Kind::Trait][..],
            &[Kind::Function, Kind::Value],
        ] {
            let items = of(kinds);
            if !items.is_empty() {
                let code: Vec<_> = items.into_iter().map(with_comment).collect();
                write!(out, "\n```ml\n{}\n```\n", code.join("\n\n")).ok();
            }
        }
    }
    out
}

/// An opaque type as an item of a list, as there is no code of it to show.
fn opaque_line(item: &Item) -> String {
    // The name with its parameters, such as `Map[K, V]`.
    let name = item
        .code
        .split_once("type ")
        .map_or(&*item.code, |(_, name)| name);
    let words: Vec<_> = item.comment.split_whitespace().collect();
    let mut line = format!("- `{name}`, an opaque type. {}", words.join(" "));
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
