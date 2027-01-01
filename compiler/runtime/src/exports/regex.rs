//! The functions of `std/text/regex` (PRG-51).

#[cfg(not(feature = "regex"))]
use asterion_runtime_panics::failure;
#[cfg(feature = "regex")]
use asterion_runtime_values::regex;

#[cfg(feature = "regex")]
pub(crate) extern "C" fn ast_regex_valid(pattern: u64) -> u64 {
    regex::valid(pattern)
}

/// The start program without `regex` never runs code that uses `std/text/regex`, because the compiler
/// chooses the one with it. A program that got here anyway is told so.
#[cfg(not(feature = "regex"))]
pub(crate) extern "C" fn ast_regex_valid(_pattern: u64) -> u64 {
    missing()
}

#[cfg(feature = "regex")]
pub(crate) extern "C" fn ast_regex_is_match(pattern: u64, text: u64) -> u64 {
    u64::from(regex::is_match(pattern, text))
}

#[cfg(not(feature = "regex"))]
pub(crate) extern "C" fn ast_regex_is_match(_pattern: u64, _text: u64) -> u64 {
    missing()
}

#[cfg(feature = "regex")]
pub(crate) extern "C" fn ast_regex_matches(
    pattern: u64,
    text: u64,
    most: u64,
    between: u64,
) -> u64 {
    regex::matches(pattern, text, most, between != 0)
}

#[cfg(not(feature = "regex"))]
pub(crate) extern "C" fn ast_regex_matches(
    _pattern: u64,
    _text: u64,
    _most: u64,
    _between: u64,
) -> u64 {
    missing()
}

#[cfg(feature = "regex")]
pub(crate) extern "C" fn ast_regex_group_names(pattern: u64) -> u64 {
    regex::group_names(pattern)
}

#[cfg(not(feature = "regex"))]
pub(crate) extern "C" fn ast_regex_group_names(_pattern: u64) -> u64 {
    missing()
}

#[cfg(not(feature = "regex"))]
fn missing() -> ! {
    failure::panic("this start program has no regular expressions: use `--target native`")
}
