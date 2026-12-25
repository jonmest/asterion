//! What people look for in their own words, which `stdlib/tasks.txt` lists.

use std::collections::BTreeSet;

use asterion_doc::{Answer, Module, ModuleText};

/// The library, and a module of a program with this text.
fn modules(shop: &str) -> Vec<Module> {
    let mut texts = vec![ModuleText {
        package: "shop",
        path: "shop/letters",
        text: shop,
    }];
    texts.extend(asterion_compile::library().map(|(path, text)| ModuleText {
        package: "std",
        path,
        text,
    }));
    asterion_doc::read(&texts)
}

/// The names that the words lead to, or nothing if nothing is known about them.
fn known(modules: &[Module], words: &str) -> Option<Vec<String>> {
    match asterion_doc::find(modules, words) {
        Answer::Known { found, note } => {
            assert!(!found.is_empty() || note.is_some(), "{words}");
            Some(found.iter().map(asterion_doc::Found::name).collect())
        }
        Answer::Named(_) | Answer::Similar { .. } | Answer::Nothing => None,
    }
}

// [CMD-06]
#[test]
fn every_task_leads_to_the_names_in_its_line() {
    let modules = modules("");
    let mut seen = BTreeSet::new();
    let mut wrong = Vec::new();
    let tasks = include_str!("../../../../../../stdlib/tasks.txt");
    for line in tasks.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (phrases, rest) = line.split_once(": ").expect(line);
        let names = rest.split_once("- ").map_or(rest, |(names, _)| names);
        let names = names.split(", ").map(str::trim);
        let names: Vec<_> = names.filter(|name| !name.is_empty()).collect();
        for phrase in phrases.split(", ") {
            assert!(seen.insert(phrase), "`{phrase}` is there twice");
            // `None` is what has a name of its own, which the search never gets to.
            let found = known(&modules, phrase);
            if found.as_deref().is_none_or(|found| found != names) {
                wrong.push(format!("`{phrase}` finds {found:?} and not {names:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(seen.len() > 200, "{}", seen.len());
}

// [CMD-06]
#[test]
fn tasks_are_found_in_other_words_and_after_the_names_of_a_program() {
    let all = modules("");
    let reading = known(&all, "reading some files").expect("a task");
    assert_eq!(reading.first().map(String::as_str), Some("Files.read_text"));
    let every = known(&all, "how do I run something every minute?").expect("a task");
    assert_eq!(every.first().map(String::as_str), Some("jobs.repeated"));
    assert_eq!(
        known(&all, "send mail to a customer").map(|all| all.len()),
        Some(1)
    );
    // One word of a long question does not decide what it is about.
    assert_eq!(known(&all, "the thread of a needle in a haystack"), None);
    let shop = "/// Letters.\n\n/// Sends a mail.\npub fn send_mail() -> Unit {}\n";
    let own = modules(shop);
    let Answer::Similar { found, all_words } = asterion_doc::find(&own, "send mail") else {
        panic!("the function of the program is what is meant");
    };
    assert!(all_words);
    assert_eq!(
        found.first().map(asterion_doc::Found::name).as_deref(),
        Some("letters.send_mail")
    );
}
