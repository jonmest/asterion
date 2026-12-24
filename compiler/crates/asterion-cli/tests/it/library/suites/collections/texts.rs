//! What is right for scripts on texts and characters: `str` and `char`.

use crate::library::suites::chance::Chance;

use super::scripts::{Kind, Step};

/// Characters of one to four bytes, white space of several kinds, a letter that becomes two, one whose
/// small form depends on its place, and an accent that belongs to the letter before it.
const CHARACTERS: [&str; 24] = [
    "a", "a", "a", "b", "B", "7", "f", " ", " ", "\n", "\n", "\r\n", "\t", "\r", "/", "é", "ß",
    "İ", "Σ", "😀", "\u{a0}", "\u{2003}", "\u{200b}", "e\u{301}",
];

pub(super) const KIND: Kind = Kind {
    name: "texts",
    most: 30,
    names: &[
        "keep",
        "kept",
        "is",
        "append",
        "append",
        "append",
        "append",
        "append twice",
        "prepend",
        "trim",
        "trim_start",
        "trim_end",
        "take",
        "skip",
        "replace",
        "replace",
        "repeat",
        "pad_start",
        "pad_end",
        "to_upper",
        "to_lower",
        "backwards",
        "sizes",
        "contains",
        "contains",
        "strip",
        "split",
        "split",
        "split_once",
        "split_last",
        "lines",
        "words",
        "bytes",
        "chars",
    ],
    arguments,
    model,
};

fn arguments(chance: &mut Chance, name: &str) -> Vec<String> {
    match name {
        "take" | "skip" | "pad_start" | "pad_end" | "bytes" => vec![chance.below(20).to_string()],
        "repeat" => vec![chance.below(4).to_string()],
        "is" | "append" | "append twice" | "prepend" => vec![text(chance, 0, 12)],
        // What is searched for is short, so that it is found.
        _ => vec![text(chance, 1, 2), text(chance, 0, 3)],
    }
}

fn text(chance: &mut Chance, least: usize, more: usize) -> String {
    let count = least + chance.below(more);
    (0..count)
        .map(|_| CHARACTERS[chance.below(CHARACTERS.len())])
        .collect()
}

fn model(steps: &[Step]) -> Vec<String> {
    let mut text = String::new();
    let mut kept = String::new();
    let mut answers = Vec::new();
    for step in steps {
        let mut answer = None;
        match step.name {
            "keep" => kept.clone_from(&text),
            "kept" => answer = Some(kept.clone()),
            _ => match changed(step, &text) {
                Some(new) => text = new,
                None => answer = Some(asked(step, &text)),
            },
        }
        answers.push(answer.unwrap_or_else(|| text.clone()));
    }
    answers
}

/// The text after a step that changes it.
fn changed(step: &Step, text: &str) -> Option<String> {
    let (part, count) = (step.text(0), step.count(0));
    let missing = count.saturating_sub(text.chars().count());
    Some(match step.name {
        "is" => part.to_owned(),
        "append" => format!("{text}{part}"),
        "append twice" => format!("{text}{part}{text}"),
        "prepend" => format!("{part}{text}"),
        "trim" => text.trim().to_owned(),
        "trim_start" => text.trim_start().to_owned(),
        "trim_end" => text.trim_end().to_owned(),
        "take" => text.chars().take(count).collect(),
        "skip" => text.chars().skip(count).collect(),
        "replace" => text.replace(part, step.text(1)),
        "repeat" => text.repeat(count),
        "pad_start" => format!("{}{text}", "😀".repeat(missing)),
        "pad_end" => format!("{text}{}", " ".repeat(missing)),
        "to_upper" => text.to_uppercase(),
        "to_lower" => text.to_lowercase(),
        "backwards" => text.chars().rev().collect(),
        _ => return None,
    })
}

/// What a step gives that changes nothing.
fn asked(step: &Step, text: &str) -> String {
    let part = step.text(0);
    let pieces = |pieces: Vec<&str>| pieces.join("\u{3}");
    let pair = |pair: Option<(&str, &str)>| {
        pair.map_or_else(
            || "none".to_owned(),
            |(first, second)| pieces(vec![first, second]),
        )
    };
    match step.name {
        "sizes" => {
            let blank = text.trim().is_empty();
            format!(
                "{:?}",
                (text.len(), text.chars().count(), text.is_empty(), blank)
            )
        }
        "contains" => {
            let ends = (text.starts_with(part), text.ends_with(part));
            format!(
                "{:?}",
                (text.contains(part), ends, text == part, text.cmp(part))
            )
        }
        "strip" => {
            let (start, end) = (text.strip_prefix(part), text.strip_suffix(part));
            pieces(vec![start.unwrap_or("-"), end.unwrap_or("-")])
        }
        "split" => pieces(text.split(part).collect()),
        "split_once" => pair(text.split_once(part)),
        "split_last" => pair(text.rsplit_once(part)),
        "lines" => pieces(text.lines().collect()),
        "words" => pieces(text.split_whitespace().collect()),
        "bytes" => {
            let bytes: Vec<u8> = text.bytes().skip(step.count(0)).collect();
            let again = str::from_utf8(&bytes).unwrap_or("none");
            format!("{bytes:?} {again}")
        }
        "chars" => {
            let all: Vec<String> = text.chars().map(about).collect();
            all.join(" ")
        }
        other => panic!("there is no step {other}"),
    }
}

fn about(character: char) -> String {
    let kinds = [
        character.is_ascii_digit(),
        character.is_alphabetic(),
        character.is_ascii_alphabetic(),
        character.is_whitespace(),
    ];
    let kinds: String = kinds
        .map(|is_so| if is_so { '1' } else { '0' })
        .iter()
        .collect();
    // A character that would become several stays as it is.
    let one = |mut other: Vec<char>| {
        if other.len() == 1 {
            other.remove(0)
        } else {
            character
        }
    };
    let upper = one(character.to_uppercase().collect());
    let lower = one(character.to_lowercase().collect());
    let digit = character
        .to_digit(16)
        .map(|digit| digit.to_string())
        .unwrap_or_default();
    format!("{}:{kinds}{upper}{lower}{digit}true", u32::from(character))
}
