//! Finding documentation by a name, or by words that are in it (CMD-06).

use asterion_spec::library;

use crate::modules::{Kind, Module};
use crate::search::found::{self, Found};
use crate::search::tasks::{self, Task};
use crate::search::words::{self, Rank};

/// What a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer<'modules> {
    /// Everything with this name.
    Named(Vec<Found<'modules>>),
    /// Nothing has the name, but it is known what people mean by these words.
    Known {
        /// Where to look, the first place first. Empty if the library has nothing for it.
        found: Vec<Found<'modules>>,
        /// What to know about it.
        note: Option<&'static str>,
    },
    /// Nothing has the name, but words of it are in these names and comments, the best ones first.
    Similar {
        /// What has them.
        found: Vec<Found<'modules>>,
        /// Whether each has all of the words, and not only some.
        all_words: bool,
    },
    /// There is nothing.
    Nothing,
}

/// Finds what is called `name`, or else what has it as another name, or has all of its words.
#[must_use]
pub fn find<'modules>(modules: &'modules [Module], name: &str) -> Answer<'modules> {
    let all = found::everything(modules);
    let having = |has_name: &dyn Fn(&Found<'_>) -> bool| -> Vec<_> {
        let having = all.iter().filter(|found| has_name(found));
        having.copied().collect()
    };
    let mut named = having(&|found| found.is_called(name));
    // The path of a module is that module, also if a type has its name.
    let is_path =
        |found: &&Found<'_>| matches!(found, Found::Module(module) if module.path == name);
    if let Some(module) = named
        .iter()
        .find(is_path)
        .copied()
        .filter(|_| name.contains('/'))
    {
        named = vec![module];
    }
    if named.is_empty() {
        // `Array`, `String`, and `Char` are declared nowhere: what is said of them is in their module.
        named = having(
            &|found| matches!(found, Found::Module(module) if library::module_with_functions_of(name) == Some(&*module.path)),
        );
    }
    if named.is_empty() {
        // A folder of modules without one of its own, such as `std/system`.
        named = having(
            &|found| matches!(found, Found::Module(module) if found::is_in_folder(&module.path, name)),
        );
    }
    if named.is_empty() {
        named = having(&|found| found.has_variant(name));
    }
    if named.is_empty() {
        named = having(&|found| found.is_known_as(name));
        // What the library says about these words is better than all that has them as another name.
        if let Some(task) =
            tasks::called(name).filter(|_| !named.is_empty() && named.iter().all(is_library))
        {
            return known(&all, &task);
        }
    }
    if named.is_empty() {
        named = having(&|found| found.is_of_number(name));
    }
    // A type that has a function of its own does not get that of a trait.
    let is_own = |found: &Found<'_>| !matches!(found, Found::Member(_, item, _) if item.kind == Kind::Trait && !name.starts_with(&item.name));
    if name.contains('.') && named.iter().any(is_own) {
        named.retain(is_own);
    }
    if !named.is_empty() {
        return Answer::Named(named);
    }
    similar(&all, name)
}

/// What has the words of `text`, or what is known about them.
fn similar<'modules>(all: &[Found<'modules>], text: &str) -> Answer<'modules> {
    let words = words::of(text);
    // A function `send_mail` of the program is what is meant, whatever the library says about sending mail.
    let is_own = |found: &Found<'_>| {
        !is_library(found) && Rank::of(found, &words).is_some_and(|rank| rank.has_all(&words))
    };
    let task = tasks::about(&words).filter(|_| !all.iter().any(is_own));
    if let Some(task) = task {
        return known(all, &task);
    }
    for all_words in [true, false] {
        let ranked = all.iter().enumerate();
        let ranked = ranked.filter_map(|(at, found)| {
            let rank = Rank::of(found, &words)?;
            (rank.has_all(&words) == all_words && rank.is_near(&words)).then_some((
                rank.key(),
                at,
                *found,
            ))
        });
        let mut ranked: Vec<_> = ranked.collect();
        ranked.sort_by_key(|(key, at, _)| (*key, *at));
        if !ranked.is_empty() {
            let found = ranked.into_iter().map(|(_, _, found)| found).collect();
            return Answer::Similar { found, all_words };
        }
    }
    Answer::Nothing
}

fn is_library(found: &Found<'_>) -> bool {
    let path = &found.module().path;
    path == "prelude" || path.starts_with("std/")
}

/// The places that a task names.
fn known<'modules>(all: &[Found<'modules>], task: &Task) -> Answer<'modules> {
    let found = task.names.iter().filter_map(|name| {
        let mut all = all.iter();
        all.find(|found| found.name() == *name).copied()
    });
    Answer::Known {
        found: found.collect(),
        note: task.note,
    }
}
