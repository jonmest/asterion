//! Web servers and the client on hyper and the threads of the reactor (PRG-18, PRG-19): servers
//! that read bodies whole or in parts, answers whole or in parts, and requests whose answers are
//! read in parts. Only HTTP/1.1 without TLS so far.

mod answers;
mod arrived;
mod client;
mod gone;
mod io;
mod outgoing;
mod problems;
mod servers;
mod shapes;
mod streams;
mod timer;
mod writers;

pub(crate) use answers::watch_of;
pub(crate) use answers::{answer, answer_parts};
pub(crate) use arrived::Bodies;
pub(crate) use client::{open, send};
pub(crate) use servers::{listen, next, stop};
pub(crate) use streams::{close, end_body, read};
pub(crate) use writers::{end, reply, stop as stop_writer, write};
