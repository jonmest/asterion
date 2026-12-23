//! Blank lines, and the order of imports.

use std::fmt::Write;

fn tidy(code: &str) -> String {
    let formatted = asterion_fmt::format(code).unwrap();
    assert_eq!(asterion_fmt::format(&formatted).unwrap(), formatted);
    formatted
}

/// The body of a function without its blank lines, which has to come back with all of them.
#[track_caller]
fn comes_back(body: &str) {
    let lines = body.lines().fold(String::new(), |mut lines, line| {
        let indent = if line.is_empty() { "" } else { "  " };
        writeln!(lines, "{indent}{line}").unwrap();
        lines
    });
    let code = format!("fn f() {{\n{lines}}}\n");
    let wall = code.replace("\n\n", "\n");
    assert_eq!(tidy(&wall), code);
}

// [ARC-24]
#[test]
fn a_short_block_has_no_blank_lines_that_nobody_wrote() {
    comes_back(
        "let mut highest = 0
let mut count = 0
for note in notes {
  if note.id > highest { highest = note.id }
  count += 1
}
let next = highest + 1
count += next
log(count)
next",
    );
}

// [ARC-24]
#[test]
fn a_long_block_separates_what_takes_several_lines() {
    comes_back(
        "let first = 1
let second = 2

for note in notes {
  a(note)
}

if first > second {
  b()
}

c()
d()
let_go()",
    );
}

// [ARC-24]
#[test]
fn a_single_line_stays_with_what_it_prepares() {
    comes_back(
        "let mut count = 0
for note in notes {
  count += 1
}

let mut sum = 0
for note in notes {
  sum += note.size
}

// How large one is.
let mean = sum / count
print(mean)
mean",
    );
}

// [ARC-24]
#[test]
fn a_single_line_stays_with_the_long_let_that_it_uses() {
    comes_back(
        "let own = handle ask(1) {
  Ask.ask(x) => resume(x)
  Ask.name() => resume(name)
}
assert(own == 22)

let other = handle ask(2) {
  Ask.ask(x) => resume(x)
  Ask.name() => resume(name)
}

assert(other == 23)
assert(own != other)",
    );
}

// [ARC-24]
#[test]
fn a_let_after_something_else_starts_a_step() {
    comes_back(
        "let made = post(\"/links\")
assert(made.status == 201)
assert(made.text() == \"1\")

let first = ask(\"/1\")
assert(first.status == 302)
assert(first.text() == \"\")

let second = ask(\"/2\")
let third = ask(\"/3\")
assert(second.status == 404)
assert(third.status == 404)
assert(third.text() == \"\")",
    );
}

// [ARC-24]
#[test]
fn several_handlers_are_a_group() {
    comes_back(
        "let settings = load()
with log.ignored
let key = settings.key

with metrics.in_memory
with trace.ignored
with database.connect(settings.url)

print(\"started\")
print(key)
print(settings.address)
print(settings.name)
serve(settings)",
    );
}

// [ARC-24]
#[test]
fn long_arms_are_apart_and_short_ones_together() {
    comes_back(
        "handle body() {
  Store.all() => resume(all)
  Store.find(id) => resume(all.get(id))

  Store.add(note) => {
    all = all.push(note)
    resume(())
  }

  // It is gone after this.
  Store.remove(id) => resume(())
  Store.count() => resume(all.len())
  Store.name() => resume(name)
  Store.size() => resume(size)
}",
    );
}

// [ARC-24]
#[test]
fn members_with_comments_are_apart_in_a_long_list() {
    let mut effect = "effect Store {\n".to_owned();
    for name in ["a", "b", "c", "d", "e", "f"] {
        writeln!(effect, "  /// Does {name}.\n  fn {name}() -> i32\n").unwrap();
    }
    let effect = format!("{}\n}}\n", effect.trim_end());
    assert_eq!(tidy(&effect.replace("\n\n", "\n")), effect);
    let short =
        "effect Store {\n  /// Does a.\n  fn a() -> i32\n  /// Does b.\n  fn b() -> i32\n}\n";
    assert_eq!(tidy(short), short);
}

// [ARC-24]
#[test]
fn declarations_are_apart_unless_they_are_a_group_of_short_ones() {
    let code = "type A = String\ntype B = String\nfn a() -> i32 { 1 }\nfn b() -> i32 { 2 }\n\
                /// About c.\nlet c = 1\nlet d = 2\n";
    let lines = "type A = String\ntype B = String\n\nfn a() -> i32 { 1 }\n\nfn b() -> i32 { 2 }\n\n\
                 /// About c.\nlet c = 1\nlet d = 2\n";
    assert_eq!(tidy(code), lines);
}

// [ARC-24]
#[test]
fn imports_are_sorted_with_the_standard_library_first() {
    let code = "/// About the module.\n\nimport store with Store, Account\nimport std/encoding\n\
                import board_api\nimport std/http/route\nimport std/http with Request\nfn f() { a() }\n";
    let sorted = "/// About the module.\n\nimport std/http with Request\nimport std/http/route\n\
                  import std/encoding\n\nimport board_api\nimport store with Account, Store\n\n\
                  fn f() { a() }\n";
    assert_eq!(tidy(code), sorted);
    // Groups among the others are kept, each in its order.
    let groups =
        "import std/encoding\n\nimport ui/page\nimport ui/routes\n\nimport app\nimport store\n";
    assert_eq!(tidy(groups), groups);
    // A comment may be about all of the imports after it.
    let commented = "import store\n\n// Only for tests.\nimport app\nimport std/encoding\n";
    assert_eq!(tidy(commented), commented);
}

// [ARC-24], [MOD-33]
#[test]
fn imports_that_pass_on_names_keep_their_order() {
    let code = "/// YAML.\n\n/// Writing\npub import yaml/writer with to_text, encode_text\n\
                import yaml/parser\npub   import yaml/other with b,a\nimport std/encoding\n/// Reading\n\
                pub(pkg) import yaml/parser with parse_all, parse\nfn f() { a() }\n";
    let tidied = "/// YAML.\n\nimport std/encoding\n\nimport yaml/parser\n\n\
                  /// Writing\npub import yaml/writer with to_text, encode_text\n\
                  pub import yaml/other with b, a\n\n\
                  /// Reading\npub(pkg) import yaml/parser with parse_all, parse\n\nfn f() { a() }\n";
    assert_eq!(tidy(code), tidied);
    let long = "pub import std/http/fields with\n  first_name_of_many, another_name, \
                and_a_third_name, z, b_name_that_is_long, a_name\n";
    assert_eq!(tidy(long), long);
}
