//! Making bytes smaller and back (PRG-73), which the start program without the feature `full` does not
//! have. `asterion` gives that one to no program that calls one of these.

#[cfg(feature = "full")]
use asterion_runtime_compress as compress;

pub(crate) extern "C" fn ast_compress_start(encoding: u64, packs: u64, level: u64) -> u64 {
    compress::start(encoding, packs, level)
}

pub(crate) extern "C" fn ast_compress_add(worker: u64, bytes: u64, last: u64) -> u64 {
    u64::from(compress::add(worker, bytes, last))
}

pub(crate) extern "C" fn ast_compress_take(worker: u64) -> u64 {
    compress::take(worker)
}

pub(crate) extern "C" fn ast_compress_problem(worker: u64) -> u64 {
    compress::problem(worker)
}

pub(crate) extern "C" fn ast_compress_crc32(before: u64, bytes: u64) -> u64 {
    compress::crc32(before, bytes)
}

pub(crate) extern "C" fn ast_compress_pack_cached(
    encoding: u64,
    level: u64,
    key: u64,
    bytes: u64,
) -> u64 {
    compress::pack_cached(encoding, level, key, bytes)
}

/// What a start program without them has.
#[cfg(not(feature = "full"))]
mod compress {
    use asterion_runtime_panics::failure;

    const MISSING: &str = "this start program cannot make bytes smaller";

    pub(super) fn start(_: u64, _: u64, _: u64) -> u64 {
        failure::panic(MISSING)
    }

    pub(super) fn add(_: u64, _: u64, _: u64) -> bool {
        failure::panic(MISSING)
    }

    pub(super) fn take(_: u64) -> u64 {
        failure::panic(MISSING)
    }

    pub(super) fn problem(_: u64) -> u64 {
        failure::panic(MISSING)
    }

    pub(super) fn crc32(_: u64, _: u64) -> u64 {
        failure::panic(MISSING)
    }

    pub(super) fn pack_cached(_: u64, _: u64, _: u64, _: u64) -> u64 {
        failure::panic(MISSING)
    }
}
