//! What a person can say about programs that are made at random.

use std::env;

/// A number from the environment, or `default`.
pub(super) fn number(name: &str, default: u64) -> u64 {
    text(name)
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// Text from the environment.
pub(super) fn text(name: &str) -> Option<String> {
    env::var_os(name).and_then(|value| value.into_string().ok())
}
