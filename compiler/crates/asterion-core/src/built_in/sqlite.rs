//! The functions of a database in memory, which only the native target has (decision 0052).

/// A function of `std/sqlite` for a database in memory (PRG-70).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqliteOperation {
    /// Makes a new database.
    Memory,
    /// Runs a statement.
    Run,
    /// Begins a transaction.
    Begin,
    /// Keeps the changes of a transaction.
    Commit,
    /// Ends the use of a transaction.
    Finish,
}

impl SqliteOperation {
    /// All of them.
    pub(super) const ALL: [Self; 5] = [
        Self::Memory,
        Self::Run,
        Self::Begin,
        Self::Commit,
        Self::Finish,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Memory => "sqlite_memory",
            Self::Run => "sqlite_memory_run",
            Self::Begin => "sqlite_memory_begin",
            Self::Commit => "sqlite_memory_commit",
            Self::Finish => "sqlite_memory_finish",
        }
    }
}
