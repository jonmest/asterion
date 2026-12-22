//! Numbers of the program and the runtime library: `Inspect.numbers()` (PRG-57). They are read from
//! the system and counted when the program asks, so nothing keeps them meanwhile.

use std::fs;
use std::os::unix::fs::FileTypeExt;

use asterion_runtime_fibers::threads;
use asterion_runtime_tasks as tasks;
use asterion_runtime_values::{text, values};

/// The connections to a database, as a `DatabaseNumbers` of the library has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    /// The host, the port, and the name of the database, without the user and the password.
    pub address: String,
    /// How many connections are open.
    pub connections: usize,
    /// How many of them a statement or a transaction uses.
    pub busy: usize,
    /// How many tasks wait for one.
    pub waiting: usize,
    /// How many can be open.
    pub most: usize,
}

/// `Inspect.numbers()`, with the connections to databases, which only the start program knows.
#[must_use]
pub fn numbers(pools: &[Pool]) -> u64 {
    let pools: Vec<u64> = pools.iter().map(pool).collect();
    let (threads, busy) = threads::count();
    let (files, connections) = open();
    let counts = [tasks::count_tasks(), threads, busy, files, connections];
    let mut fields = vec![memory()];
    fields.extend(counts.map(word));
    fields.push(values::object_array(&pools));
    values::fields(0, &fields, 1 << 6)
}

fn pool(pool: &Pool) -> u64 {
    let mut fields = vec![text::new(&pool.address)];
    fields.extend([pool.connections, pool.busy, pool.waiting, pool.most].map(word));
    values::fields(0, &fields, 1)
}

fn word(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// The bytes of memory that the process has, from its status, which has them in units of 1024.
fn memory() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:"));
    let number = line.and_then(|line| line.split_whitespace().next());
    let number = number.and_then(|number| number.parse().ok());
    number.unwrap_or(0_u64).saturating_mul(1024)
}

/// How many files the process has open, with everything that the system counts as one, and how many
/// of them are connections.
fn open() -> (usize, usize) {
    let Ok(folder) = fs::read_dir("/proc/self/fd") else {
        return (0, 0);
    };
    // The list itself is an open file, which has been closed again by the time that it is looked at.
    let kinds = folder
        .flatten()
        .filter_map(|entry| fs::metadata(entry.path()).ok());
    let kinds = kinds.map(|file| file.file_type().is_socket());
    kinds.fold((0, 0), |(files, sockets), is_socket| {
        (files + 1, sockets + usize::from(is_socket))
    })
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::{memory, open};

    // [PRG-57]
    #[test]
    fn an_open_connection_is_counted_and_memory_is_known() {
        let (files, connections) = open();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        assert_eq!(open(), (files + 1, connections + 1));
        drop(listener);
        assert!(memory() > 100_000);
    }
}
