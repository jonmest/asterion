//! What the targets know about time zones, for `std/time`.

/// A question to the database of time zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneOperation {
    /// Whether it has a name (PRG-58).
    IsKnown,
    /// The seconds that a time zone is ahead of UTC at a moment, as an `i64` (PRG-58).
    Offset,
    /// The names that it lists, as an array of texts (PRG-137).
    Names,
}

impl ZoneOperation {
    /// All of them.
    pub(super) const ALL: [Self; 3] = [Self::IsKnown, Self::Offset, Self::Names];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::IsKnown => "zone_is_known",
            Self::Offset => "zone_offset",
            Self::Names => "zone_names",
        }
    }
}
