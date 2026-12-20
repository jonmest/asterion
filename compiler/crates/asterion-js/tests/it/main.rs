//! Tests that turn Core into JavaScript. Whether it does the right thing is tested by running the
//! programs in `tests/conformance/`.

#[cfg(test)]
mod javascript;
#[cfg(test)]
mod loops;
#[cfg(test)]
mod runtime;
mod traits;
