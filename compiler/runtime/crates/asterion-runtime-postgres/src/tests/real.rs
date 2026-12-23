//! Tests with a real server, which run only if `ASTERION_TEST_POSTGRES` holds its address. Its
//! certificate has to be the one of these tests. `ASTERION_TEST_POOLER` is the address of the same
//! database through a pooler that shares connections between transactions. `just check-postgres`
//! starts such servers and runs everything.

mod database;
mod listening;
mod logins;
mod migrations;
mod network;
mod rows;
mod settings;
mod statements;
mod types;
