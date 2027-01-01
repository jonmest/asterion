//! The functions that make bytes smaller and back, which only the native target has (decision 0050).

/// A function of `std/encoding/compress` (PRG-73).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressOperation {
    /// Makes a value of the runtime library that packs or unpacks bytes, for a name such as `gzip`.
    Start,
    /// Gives it more bytes, and says whether it can go on.
    Add,
    /// What it made of them, or `None` if they are broken.
    Take,
    /// Why they are broken.
    Problem,
    /// The CRC-32 of bytes that come after others.
    Crc32,
    /// Packs bytes at once, reusing what was packed for the same key.
    PackCached,
}

impl CompressOperation {
    /// All of them.
    pub(super) const ALL: [Self; 6] = [
        Self::Start,
        Self::Add,
        Self::Take,
        Self::Problem,
        Self::Crc32,
        Self::PackCached,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Start => "compress_start",
            Self::Add => "compress_add",
            Self::Take => "compress_take",
            Self::Problem => "compress_problem",
            Self::Crc32 => "compress_crc32",
            Self::PackCached => "compress_pack_cached",
        }
    }
}
