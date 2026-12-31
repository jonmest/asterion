//! Signals of the system, to `asterion` while it runs a program and to a native program, also with a
//! debugger, and how a program ends besides coming to its end: when it is asked to stop, when its
//! output is lost, and when a test takes too long.

mod commands;
mod debugger;
mod ends;
mod inspect;
mod left_out;
mod logs;
mod long_tests;
mod words;
