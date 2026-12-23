//! The client of Postgres on the threads of the reactor (PRG-28, PRG-125 to PRG-129): pools of
//! connections, statements with parameters, rows in parts, many rows for a table, notifications,
//! and migrations. `postgres-protocol` reads and writes the messages. What it has in common with
//! other databases is in `asterion-runtime-database`.

mod address;
mod connection;
mod listening;
mod login;
mod migrations;
mod pool;
mod problems;
mod sql;
#[cfg(test)]
mod tests;
mod value;
mod wire;

pub use listening::Listening;
pub use pool::open;
