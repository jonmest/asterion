//! Web servers and the client on hyper and the threads of the reactor (PRG-18, PRG-19): servers
//! whose requests are read in parts, answers whole or in parts, and requests whose answers are
//! read in parts, over HTTP/1.1, and over TLS also HTTP/2, and connections that go on in another
//! protocol (PRG-63). Also the request that a task of a web server answers.

mod client;
#[cfg(feature = "tls")]
mod executor;
mod io;
mod outgoing;
mod problems;
mod server;
mod shapes;
mod streams;
mod timer;
mod writers;

#[cfg(feature = "tls")]
pub use client::shared;
pub use client::{ask, begin as begin_call, close_all as close_connections};
pub use server::answers::{answer, begin};
pub use server::ending::finishing::finish;
pub use server::freeing::unused;
pub use server::requests::{
    Ended, answering, asked, border, call_handler, clause_stopped, panic_of, some_panic,
};
pub use server::servers::{listen, next, stop};
pub use streams::{close, end_body, read};
pub use writers::{end as finish_body, reply, stop as leave, write};
