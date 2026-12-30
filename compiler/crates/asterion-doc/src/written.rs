//! What code writes before a function: its module, a type, or an effect.
//!
//! `find` of `std/text/regex` takes a `Regex` first, so code has `date.find(text)`, and `new` of `std/system/uuid`
//! is `Uuid.new()` (EXP-39, EXP-40). `read_text` of `std/system/files` can be written with `files` and with
//! `Files`, because it has that effect: the documentation has what the code and the examples have more often.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::modules::{Item, Kind, ModuleText};
use crate::reading::PRELUDE;

/// How often some code calls a function with a name before it, such as `Files.read_text(`.
pub(crate) struct Calls<'text>(BTreeMap<(&'text str, &'text str), usize>);

impl<'text> Calls<'text> {
    /// Those in the code and the comments of modules.
    pub(crate) fn of(modules: &[ModuleText<'text>]) -> Self {
        let mut found = BTreeMap::new();
        let is_name = |letter: char| letter.is_alphanumeric() || letter == '_';
        let last = |text: &'text str| -> (&'text str, &'text str) {
            let start = text.trim_end_matches(is_name);
            (start, text.get(start.len()..).unwrap_or_default())
        };
        for module in modules {
            // Each part but the last ends before a `(`.
            for part in module.text.split('(') {
                let (start, name) = last(part);
                let Some(start) = start.strip_suffix('.').filter(|_| !name.is_empty()) else {
                    continue;
                };
                let (start, before) = last(start);
                if !before.is_empty() && !start.ends_with('.') {
                    *found.entry((before, name)).or_insert(0) += 1;
                }
            }
        }
        Self(found)
    }

    fn count(&self, before: &str, name: &str) -> usize {
        self.0.get(&(before, name)).copied().unwrap_or_default()
    }
}

/// Notes it for the functions that others can import. For the others, their index knows it.
pub(crate) fn note(path: &str, items: &mut [Item], calls: &Calls<'_>) {
    let named = |kinds: &[Kind]| -> Vec<String> {
        let named = items.iter().filter(|item| kinds.contains(&item.kind));
        named.map(|item| item.name.clone()).collect()
    };
    // Nobody imports a type from the prelude, so what the prelude itself declares is only for its own types.
    let types = items.iter().filter(|item| {
        matches!(item.kind, Kind::Type | Kind::Opaque)
            && (path != PRELUDE || item.passed_on.is_none())
    });
    let types: Vec<_> = types.map(|item| item.name.clone()).collect();
    let module = path.rsplit('/').next().unwrap_or(path);
    let mut effects = named(&[Kind::Effect]).into_iter();
    let own = effects.find(|name| name.to_lowercase() == module);
    let can_be = |item: &&Item| item.kind == Kind::Function && item.of.is_none();
    let has_own = |item: &Item| own.as_ref().is_some_and(|own| has(&item.code, own));
    let written = |before: &str| -> usize {
        let functions = items.iter().filter(can_be).filter(|item| has_own(item));
        functions.map(|item| calls.count(before, &item.name)).sum()
    };
    let effect = own.as_ref().filter(|own| written(own) > written(module));
    for item in &mut *items {
        if !can_be(&&*item) {
            continue;
        }
        // An index that passes on a function with its own effect means it as one of the module.
        let of_type = item.passed_on.is_none() || !has_own(item);
        let ty = types.iter().find(|ty| of_type && is_about(item, ty));
        let with = |before: &str| calls.count(before, &item.name);
        let effect = match own.as_ref().map(|own| with(own).cmp(&with(module))) {
            Some(Ordering::Greater) => own.as_ref(),
            Some(Ordering::Less) => None,
            // Nobody calls it here: it is written as the others are.
            Some(Ordering::Equal) | None => effect,
        };
        item.written_with = ty.or(effect.filter(|_| has_own(item))).cloned();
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
fn has(code: &str, effect: &str) -> bool {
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
        let text = "/// Doors.\n///\n/// ```ml\n/// Doors.open_all(3)\n/// Doors.open_all(4)\n\
                    /// with doors.held(3)\n/// ```\n\n\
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
        assert_eq!(
            written,
            [
                ("new", "Door"),
                ("id", "Door"),
                ("open_all", "Doors"),
                // Nobody calls it here, so it is as most others.
                ("close_all", "Doors"),
            ]
        );
    }
}
