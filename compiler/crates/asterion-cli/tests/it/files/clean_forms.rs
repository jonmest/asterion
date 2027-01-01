//! Each abstraction costs what the same thing costs by hand, in instructions and in objects (decision 0137).
//!
//! `tests/abstractions/` has a file for each subject, with pairs of functions: `map_clean` as people like to write it,
//! and `map_by_hand` as a good programmer would write it to be fast. `costs.txt` beside them has a line for each pair,
//! with the numbers of two programs: one without a server, and one with one, where a panic ends only a request. The
//! clean form may take a twentieth more. One that takes more today is a debt: its line says why, and its numbers may
//! only go down. One that takes no more and makes more objects says why too, and may not make more than that. What got
//! cheaper passes, and `target/tmp/cheaper.txt` and `target/tmp/cheaper-with-a-server.txt` say so: `just check` then
//! asks for new numbers. Needs the runtime library and `asterion-steps` next to `asterion`: `just runtime`.
//!
//! `ASTERION_COSTS_WRITE=1` writes the numbers of today, as `just costs-write` does.

mod compared;
mod costs;
mod measured;
mod program;
