//! Regular expressions on the native target (PRG-51).

use std::process::Output;

use crate::files::folder;
use crate::program;

/// Runs `source` as a test file with the target, and gives back what `asterion` printed.
fn run(name: &str, target: &str, source: &str) -> Output {
    let file = folder::empty(name).join("src/check.ast");
    folder::write(&file, source);
    program::asterion(&["test", "--target", target, file.to_str().unwrap()])
}

const GOOD: &str = r#"
import std/text/regex as re with Regex, regex
import std/testing with assert_panics

test "find, find all, and character offsets" {
  let pattern = regex"a"
  let found = pattern.find("éa😀a").expect("a match")
  assert(found.start() == 1 && found.end() == 2 && found.text() == "a")
  assert(pattern.find_all("éa😀a").map(fn(found) found.start()) == [1, 3])
  assert(pattern.is_match("éa") && !pattern.is_match("b"))
  assert(regex"z".find("abc") == None)
}

test "captures with names" {
  let pattern = regex"(?<year>\d{4})-(?<month>\d{2})(?:-(?<day>\d{2}))?"
  let found = pattern.find("on 2026-12").expect("no match")
  assert(found.start() == 3 && found.end() == 10 && found.group(0) == Some("2026-12"))
  assert(found.named("year") == Some("2026") && found.group(1) == Some("2026"))
  assert(found.named("month") == Some("12") && found.group(2) == Some("12"))
  assert(found.named("day") == None)
  assert(found.group(3) == None && found.group(4) == None && found.named("week") == None)
  assert(pattern.find("none") == None)
}

test "replace with a function, split, and compile" {
  let numbers = regex"\d+"
  let changed = numbers.replace("a12b3", fn(found) "[${found.text()}]")
  assert(changed == "a[12]b[3]")
  assert(regex",\s*".split("a, b,c") == ["a", "b", "c"])
  assert(regex"x".split("abc") == ["abc"])
  assert(regex"(a)|(?<n>b)".split("xaybz") == ["x", "y", "z"])
  assert(regex"((a)b)+".split("ababcab") == ["", "c", ""])
  let pattern = match Regex.parse("\\b[a-z]+") {
    Ok(pattern) => pattern
    Err(_) => panic("a valid pattern")
  }
  assert(pattern.is_match("abc"))
  match Regex.parse("[") {
    Ok(_) => assert(false)
    Err(error) => assert(error.display().contains("is not a regular expression"))
  }
  assert(assert_panics { re.regex(["["], []) }.contains("regular expression"))
}

test "a backslash in a template" {
  let mail = regex"\b\w+@\w+\.com\b"
  assert(mail.find("to ann@example.com, now").map(fn(found) found.text()) == Some("ann@example.com"))
  assert(Regex.parse("\\b\\w+@\\w+\\.com\\b") == Ok(mail))
  assert(regex"\\$\d+".is_match("for $25") && !regex"\\$\d+".is_match("for 25"))
  assert(regex"5\$".is_match("25") && !regex"5\$".is_match("5$"))
  assert(regex"a\tb\n\"\u{e9}\S\\\\".is_match("a\tb\n\"é!\\"))
  let digits = regex"\d+"
  assert(regex"^\s${digits}\s$$".is_match(" 12 "))
}
"#;

// [PRG-51]
#[test]
fn patterns_find_capture_replace_and_split_with_character_offsets() {
    let output = run("regex_good", "native", GOOD);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    let results = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(output.status.code(), Some(0), "{errors}\n{results}");
    assert!(results.contains("4 of 4 tests passed"), "{results}");
}

const VALUES: &str = r#"
import std/text/regex with Regex

test "a text from outside stands for itself" {
  let exactly = fn(name: String) regex"^${name}$"
  for name in [
    ".*",
    "a|b",
    "(",
    "[a-z",
    "\\",
    "^",
    "$",
    "a.b",
    "{2}",
    "a#b",
    "x y",
    "é😀",
    "",
  ] {
    assert(exactly(name).is_match(name))
    assert(!exactly(name).is_match("something else"))
  }

  assert(!exactly("a.b").is_match("a-b"))
}

test "a text in a class adds its characters" {
  let quotes = "]^-\\&&~~"
  let one = regex"^[${quotes}]$"
  for character in ["]", "^", "-", "\\", "&", "~"] {
    assert(one.is_match(character))
  }
  assert(!one.is_match("a"))
}

test "a pattern in a pattern stays one, and is one piece of it" {
  let word: Regex = regex"cat|dog"
  let words = regex"^${word}(?: ${word})*$"
  assert(words.is_match("cat dog cat"))
  assert(!words.is_match("cat bird"))
  assert(regex"^${regex"ab"}{2}$".is_match("abab"))
  let loud = regex"(?i)cat"
  assert(regex"^${loud} dog$".is_match("CAT dog") && !regex"^${loud} dog$".is_match("CAT DOG"))
}

test "spaces of a text count, also where those of the pattern do not" {
  for name in [" ", "a b", "a #b", "\t", "\r\n", "\u{85}", "\u{a0}", "\u{2028}", "\u{3000}"] {
    let exactly = regex"(?x) ^ ${name} $ # all of it"
    assert(exactly.is_match(name) && !exactly.is_match(name.replace(" ", "")) == name.contains(" "))
    assert(!exactly.is_match(""))
  }
}

test "a pattern that ends with a comment stays one in another" {
  let commented = regex"(?x) a b # two letters"
  assert(regex"^${commented}c$".is_match("abc") && regex"${commented}|c".is_match("c"))
}

test "what a pattern shows is code that makes it" {
  assert(regex"\d+\.".debug() == "regex\"\\d+\\.\"")
  assert(regex"a\"b".debug() == "Regex.parse(\"a\\\"b\")")
}
"#;

// [PRG-51], [EXP-29]
#[test]
fn a_text_in_a_pattern_stands_for_itself_and_a_pattern_stays_one() {
    let output = run("regex_values", "native", VALUES);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    let results = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(output.status.code(), Some(0), "{errors}\n{results}");
    assert!(results.contains("6 of 6 tests passed"), "{results}");
}

// [PRG-51]
#[test]
fn a_wrong_pattern_in_a_tag_is_reported_where_it_is_written() {
    let source = "import std/text/regex with regex\n\nlet bad = regex\"[\"\n\ntest \"a\" {}\n";
    for target in ["browser", "native"] {
        let output = run("regex_bad_tag", target, source);
        assert_eq!(output.status.code(), Some(1), "{target}");
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(
            errors.contains("not a valid regular expression"),
            "{target}: {errors}"
        );
    }
}

// [PRG-51], [EXP-29]
#[test]
fn a_mistake_in_a_pattern_is_marked_in_the_pattern_as_it_is_written() {
    let source = "import std/text/regex as re with regex\n\n\
                  let bad: re.Regex = regex\"\\w+\\.\\d(\\s[z-a]\"\n\ntest \"a\" {}\n";
    let output = run("regex_marked", "native", source);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    let marked = "    \\w+\\.\\d(\\s[z-a]\n               ^^^\n";
    assert!(errors.contains(marked), "{errors}");
}

// [PRG-51]
#[test]
fn javascript_matches_simple_patterns_and_says_when_it_cannot() {
    let file = folder::empty("regex_javascript").join("src/check.ast");
    let source = r#"
import std/text/regex
import std/testing with assert_panics

test "simple pattern" {
  let pattern = regex"^(?<ms>[0-9]+)ms$"
  let found = pattern.find("12ms").expect("a match")
  assert(found.named("ms") == Some("12") && found.start() == 0 && found.end() == 4)
  assert(pattern.split("12ms") == ["", ""])
}

test "a text in a pattern is any text" {
  for text in ["ab", "a.b", "a b", "(", "]^-\\", "$5 & ~", "\t\n\u{a0}", "é😀", "a|b", "{2}", "</p>", "\"'"] {
    let exactly = regex"^(${text})-$"
    assert(exactly.find("${text}-").and_then(fn(found) found.group(1)) == Some(text))
    assert(!exactly.is_match("${text}x-") && !exactly.is_match("x-"))
    assert(regex"^[${text}]+$".is_match(text))
  }
  assert(!regex"^${"a.b"}$".is_match("axb") && !regex"^[${"a-c"}]$".is_match("b"))
  assert(regex"^[a-z0-9.@+\-]+$".is_match("a.b+c-d@e") && !regex"^\.\u{e9}$".is_match("xé"))
}

test "a sign that would mean something else needs the native target" {
  for pattern in ["^\\<a$", "^[a&&b]$", "^\\d$", "^[a-z&]$", "^\\u{d800}$", "^\\u0041$", "^a\\$", "^[é-ü]$"] {
    assert(regex.parse(pattern).is_err())
  }
}

test "another pattern says it needs the native target" {
  let message = assert_panics { regex"[0-9]{2}" }
  assert(message.contains("only the native target"))
  assert(message.contains("a pattern starts with `^`, ends with `$`"))
}
"#;
    folder::write(&file, source);
    let output = program::asterion(&["test", "--target", "browser", file.to_str().unwrap()]);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    let results = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(output.status.code(), Some(0), "{errors}\n{results}");
    assert!(results.contains("4 of 4 tests passed"), "{results}");
}
