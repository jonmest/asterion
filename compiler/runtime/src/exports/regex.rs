//! The functions of `std/regex` (PRG-51).

#[cfg(not(feature = "regex"))]
use asterion_runtime_panics::failure;
#[cfg(feature = "regex")]
use asterion_runtime_values::regex;

#[cfg(feature = "regex")]
pub(crate) extern "C" fn ast_regex_valid(pattern: u64) -> u64 {
    regex::valid(pattern)
}

/// The start program without `regex` never runs code that uses `std/regex`, because the compiler
/// chooses the one with it. A program that got here anyway is told so.
#[cfg(not(feature = "regex"))]
pub(crate) extern "C" fn ast_regex_valid(_pattern: u64) -> u64 {
    missing()
}

#[cfg(feature = "regex")]
pub(crate) extern "C" fn ast_regex_find_all(pattern: u64, text: u64) -> u64 {
    regex::find_all(pattern, text)
}

#[cfg(not(feature = "regex"))]
pub(crate) extern "C" fn ast_regex_find_all(_pattern: u64, _text: u64) -> u64 {
    missing()
}

#[cfg(feature = "regex")]
pub(crate) extern "C" fn ast_regex_capture(pattern: u64, text: u64) -> u64 {
    regex::capture(pattern, text)
}

#[cfg(not(feature = "regex"))]
pub(crate) extern "C" fn ast_regex_capture(_pattern: u64, _text: u64) -> u64 {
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
