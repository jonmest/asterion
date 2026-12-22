//! Signals of the system, to `asterion` while it runs a program and to a native program, and how a
//! program ends besides coming to its end: when it is asked to stop, when its output is lost, and
//! when a test takes too long.

mod commands;
mod ends;
mod inspect;
mod long_tests;
