//! What the library does with a cell, the place of `std/core/cell` whose value changes.

/// An operation of a cell. Each is one step: no task sees the cell in the middle of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellOperation {
    /// Puts a value into the cell and gives the one that was there (PRG-121).
    Swap,
    /// The value that is in the cell now.
    Read,
    /// Puts a value into the cell if another one is still there, and says whether it was.
    Replace,
}

impl CellOperation {
    /// All of them.
    pub(super) const ALL: [Self; 3] = [Self::Swap, Self::Read, Self::Replace];

    /// Its name.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Swap => "cell_swap",
            Self::Read => "cell_read",
            Self::Replace => "cell_replace",
        }
    }
}
