//! ML-KEM-768 (FIPS 203), which agrees on a secret in a way that a quantum computer cannot undo:
//! one side has a pair of keys, the other hides a secret with the public one, and the first finds it
//! with the private one. The code is mlkem-native in C (decision 0067).

pub mod keys;
#[cfg(test)]
mod tests;
