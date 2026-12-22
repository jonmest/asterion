//! Web servers and the client on hyper and the threads of the reactor (PRG-18, PRG-19): servers
//! that read bodies whole or in parts, answers whole or in parts, and requests whose answers are
//! read in parts, over HTTP/1.1, and over TLS also HTTP/2. Also what the native target has of
//! `std/http`: the request that a task of a web server answers, and the bytes that a reader of a
//! stream gives back (PRG-24).

mod client;
#[cfg(feature = "tls")]
mod executor;
mod io;
mod kept;
mod outgoing;
mod problems;
mod server;
mod shapes;
mod streams;
mod timer;
mod writers;

#[cfg(feature = "tls")]
pub use client::shared;
pub use client::{close_all as close_connections, open, open_tls, send};
pub use kept::{keep, kept};
pub use server::answers::{answer, answer_parts};
pub use server::arrived::Bodies;
pub use server::freeing::unused;
pub use server::requests::{answering, asked, call_handler};
pub use server::servers::{listen, listen_setup, listen_tls, next, stop};
pub use streams::{close, end_body, read};
pub use writers::{end, reply, stop as stop_writer, write};
