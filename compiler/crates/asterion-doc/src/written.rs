//! What code writes before a function: its module, or a type.
//!
//! `find` of `std/text/regex` takes a `Regex` first, so code has `date.find(text)`, and `new` of `std/system/uuid`
//! is `Uuid.new()` (EXP-39, EXP-40). `read_text` of `std/system/files` is `files.read_text(path)`.

use crate::modules::{Item, Kind};
use crate::reading::PRELUDE;

/// Notes the type for the functions that others can import. For the others, their index knows it.
pub(crate) fn note(path: &str, items: &mut [Item]) {
    // Nobody imports a type from the prelude, so what the prelude itself declares is only for its own types.
    let types = items.iter().filter(|item| {
        matches!(item.kind, Kind::Type | Kind::Opaque)
            && (path != PRELUDE || item.passed_on.is_none())
    });
    let types: Vec<_> = types.map(|item| item.name.clone()).collect();
    let effects = items.iter().filter(|item| item.kind == Kind::Effect);
    let effects: Vec<_> = effects.map(|effect| effect.name.clone()).collect();
    for item in items {
        // An index that passes on a function with an effect of the module means it as one of the module.
        let is_of_module =
            item.passed_on.is_some() && effects.iter().any(|effect| has(&item.code, effect));
        if item.kind == Kind::Function && item.of.is_none() && !is_of_module {
            let ty = types.iter().find(|ty| is_about(item, ty));
            item.written_with = ty.cloned();
        }
    }
}

/// Whether a function takes a type first, or makes one of something else. One that runs a block is about that.
fn is_about(item: &Item, ty: &str) -> bool {
    let (parameters, after) = apart(&item.code);
    if parameters.contains("body: fn(") {
        return false;
    }
    let first = parameters.split_once(':').map_or("", |(_, ty)| ty);
    let first = first.trim_start();
    let modes = ["local ", "kept "].iter();
    let first = modes.fold(first, |first, mode| {
        first.strip_prefix(mode).unwrap_or(first)
    });
    let starts = ["parse", "from_", "try_from_"];
    let makes = item.name == "new"
        || starts.iter().any(|start| item.name.starts_with(start))
        || (parameters.trim().is_empty() && item.passed_on.is_none());
    let result = after
        .trim_start()
        .strip_prefix("->")
        .map_or("", str::trim_start);
    let result = result.strip_prefix("Option[").unwrap_or(result);
    starts_with(first, ty) || (makes && starts_with(result, ty))
}

/// Whether a function itself has an effect, or gives something that has it, as a stream. One that only its
/// parameters have is not its own.
pub(crate) fn has(code: &str, effect: &str) -> bool {
    let (_, after) = apart(code);
    let mut words = after.split(|letter: char| !letter.is_alphanumeric());
    words.any(|word| word == effect)
}

fn starts_with(text: &str, name: &str) -> bool {
    let rest = text.strip_prefix(name);
    rest.is_some_and(|rest| !rest.starts_with(|next: char| next.is_alphanumeric() || next == '_'))
}

/// What is between the parentheses of a function, and what comes after them.
fn apart(code: &str) -> (&str, &str) {
    let Some((_, rest)) = code.split_once('(') else {
        return ("", "");
    };
    let mut depth = 1_usize;
    for (at, letter) in rest.char_indices() {
        match letter {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            let after = rest.get(at + 1..).unwrap_or_default();
            return (rest.get(..at).unwrap_or_default(), after);
        }
    }
    (rest, "")
}

#[cfg(test)]
mod tests {
    use crate::modules::ModuleText;

    // [CMD-06]
    #[test]
    fn a_function_is_shown_as_code_writes_it() {
        let text = "/// Doors.\n///\n/// ```ml\n/// doors.open_all(3)\n/// ```\n\n\
                    pub effect Doors { fn close(door: Door) -> Unit }\npub type Door = { id: i32 }\n\
                    pub fn new(id: i32) -> Door { Door { id } }\n\
                    pub fn id(door: local Door) -> i32 { door.id }\n\
                    pub fn open_all(count: i32) -> Unit does Doors { () }\n\
                    pub fn close_all(count: i32) -> Unit does Doors { () }\n\
                    pub fn held(count: i32) -> Unit does Doors { () }\n\
                    pub fn pretend(body: fn() -> Unit does Doors) -> Unit { () }\n\
                    pub fn both(left: Array[Door]) -> Door { left[0] }\n";
        let module = ModuleText {
            package: "shop",
            path: "shop/doors",
            text,
        };
        let modules = crate::read(&[module]);
        let items = modules.iter().flat_map(|module| &module.items);
        let written = items.filter_map(|item| Some((&*item.name, item.written_with.as_deref()?)));
        let written: Vec<_> = written.collect();
        assert_eq!(written, [("new", "Door"), ("id", "Door"),]);
    }
}
