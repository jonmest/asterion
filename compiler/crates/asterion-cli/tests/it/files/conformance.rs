//! Runs the programs in `tests/conformance/`, which are named after the rules that they check, and
//! programs that check one rule on the native target in more depth, and programs that use the
//! system for real on both targets.

mod caught;
mod client;
mod cut_streams;
mod io;
mod native;
mod parallel;
mod parts;
mod rules;
mod same;
mod stopping;
mod tls;
mod tls_server;
mod web;
