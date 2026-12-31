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
                let operations = section.operations();
                let operations =
                    operations.filter_map(|it| Some(Found::Member(module, section.effect?, it)));
                let operations: Vec<_> = operations.collect();
                out.push_str(&indented(&list(&operations), "  "));
                add_items(&mut out, module, section.items);
            }
            let inner = module.for_handlers();
            if !inner.is_empty() {
                let names: Vec<_> = inner.iter().map(|item| &*item.name).collect();
                write!(out, "\nFor a handler of your own: {}\n", names.join(", ")).ok();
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

/// A paragraph, in lines that a terminal has room for.
#[must_use]
pub fn paragraph(text: &str) -> String {
    let mut out = String::new();
    let mut width = 0;
    for word in text.split_whitespace() {
        let length = word.chars().count();
        if width > 0 && width + 1 + length > WIDEST {
            out.push('\n');
            width = 0;
        } else if width > 0 {
            out.push(' ');
            width += 1;
        }
        out.push_str(word);
        width += length;
    }
    out.push('\n');
    out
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

#[cfg(test)]
mod tests {
    use crate::{Answer, ModuleText};

    // [CMD-06]
    #[test]
    fn what_only_a_handler_needs_is_named_at_the_end() {
        let text = "/// Letters.\n\n/// The post.\npub effect Post {\n  /// Sends one.\n  \
                    fn send(text: String) -> Unit\n\n  /// Opens a box.\n  fn open() -> Box\n}\n\n\
                    /// For a handler of `Post`: a box that is open.\n/// handlers: Post\npub opaque type Box = i32\n\n\
                    /// Sends two.\npub fn send_both(first: String, other: String) -> Unit does Post {}\n\n\
                    /// How letters are lost.\npub type Loss = Fire | Rain\n";
        let modules = crate::read(&[ModuleText {
            package: "shop",
            path: "shop/post",
            text,
        }]);
        let page = |name: &str| match crate::find(&modules, name) {
            Answer::Named(found) => found.iter().map(super::page).collect::<String>(),
            Answer::Known { .. } | Answer::Similar { .. } | Answer::Nothing => String::new(),
        };
        let expected = "shop/post\n\nLetters.\n\nFunctions\n  post.send_both  Sends two.\n\n\
                        Operations of `Post`\n  Post.send  Sends one.\n\n\
                        Types\n  Loss  How letters are lost.\n\nEffects\n  Post  The post.\n\n\
                        For a handler of your own: Box\n";
        assert_eq!(page("shop/post"), expected);
        // Somebody who has the name finds it.
        assert!(
            page("Box").contains("a box that is open"),
            "{}",
            page("Box")
        );
        assert!(page("Post.open").contains("Opens a box."));
    }

    // [CMD-06]
    #[test]
    fn only_a_line_of_its_own_says_that_something_is_for_a_handler() {
        let shop = |own: &str, other: &str| {
            format!(
                "/// Its operations are for a handler, and for the others.\n{own}pub effect Shop {{\n  \
                 fn buy() -> i32\n}}\n\n/// For a handler of nothing: adds one.\n{other}\
                 pub fn add(number: i32) -> i32 {{ number + 1 }}\n"
            )
        };
        let page = |text: &str| {
            let (package, path) = ("shop", "shop/post");
            let module = ModuleText {
                package,
                path,
                text,
            };
            match crate::find(&crate::read(&[module]), "shop/post") {
                Answer::Named(found) => found.iter().map(super::page).collect::<String>(),
                Answer::Known { .. } | Answer::Similar { .. } | Answer::Nothing => String::new(),
            }
        };
        let open = page(&shop("", ""));
        assert!(
            open.contains("post.add  For a handler of nothing"),
            "{open}"
        );
        assert!(open.contains("Shop.buy"), "{open}");
        let marked = page(&shop("/// handlers: Shop\n", "/// handlers: Shop\n"));
        assert!(
            marked.contains("For a handler of your own: add\n"),
            "{marked}"
        );
        assert!(!marked.contains("Shop.buy"), "{marked}");
        assert!(!marked.contains("handlers:"), "{marked}");
    }

    // [CMD-06]
    #[test]
    fn an_effect_names_the_functions_that_use_it() {
        let text = "/// Chance.\n\n/// What nobody can guess.\npub effect Chance {\n  \
                    fn bytes(count: i32) -> Array[u8]\n}\n\n/// The one or the other.\n\
                    pub fn coin() -> Bool does Chance { Chance.bytes(1)[0] > 127 }\n\n\
                    fn both() -> Bool does Chance { coin() && coin() }\n";
        let modules = crate::read(&[ModuleText {
            package: "shop",
            path: "shop/chance",
            text,
        }]);
        let Answer::Named(found) = crate::find(&modules, "Chance") else {
            panic!("the effect is found");
        };
        let page: String = found.iter().map(super::page).collect();
        let functions = "\nFunctions\n  chance.coin  The one or the other.\n";
        assert!(page.ends_with(functions), "{page}");
    }

    #[test]
    fn a_paragraph_has_lines_that_fit() {
        let text = "word ".repeat(30);
        let lines = super::paragraph(&text);
        let lengths: Vec<_> = lines.lines().map(str::len).collect();
        assert_eq!(lengths, [99, 49]);
    }
}
