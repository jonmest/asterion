//! The functions of a database in memory, which only the native target has (decision 0052).

/// A function of `std/database/sqlite` for a database in memory (PRG-70).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqliteOperation {
    /// Makes a new database.
    Memory,
    /// Runs a statement.
    RunQuery,
    /// Runs a statement whose rows come in parts.
    OpenRows,
    /// Gives the next part of them.
    NextRows,
    /// Ends the statement.
    CloseRows,
    /// Adds rows to a table.
    CopyRows,
    /// Applies migrations.
    Apply,
    /// Begins a transaction.
    Begin,
    /// Keeps the changes of a transaction.
    Commit,
    /// Ends the use of a transaction.
    Finish,
}

impl SqliteOperation {
    /// All of them.
    pub(super) const ALL: [Self; 10] = [
        Self::Memory,
        Self::RunQuery,
        Self::OpenRows,
        Self::NextRows,
        Self::CloseRows,
        Self::CopyRows,
        Self::Apply,
        Self::Begin,
        Self::Commit,
        Self::Finish,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Memory => "sqlite_memory",
            Self::RunQuery => "sqlite_memory_run_query",
            Self::OpenRows => "sqlite_memory_open_rows",
            Self::NextRows => "sqlite_memory_next_rows",
            Self::CloseRows => "sqlite_memory_close_rows",
            Self::CopyRows => "sqlite_memory_copy_rows",
            Self::Apply => "sqlite_memory_apply",
            Self::Begin => "sqlite_memory_begin",
            Self::Commit => "sqlite_memory_commit",
            Self::Finish => "sqlite_memory_finish",
        }
    }
}
