//! Which points of the code the program came to (CMD-03).
//!
//! `asterion test --coverage` makes a file with a byte for each point and names it in
//! `ASTERION_COVERAGE`. It is shared memory, so the processes of all tests write into the same bytes,
//! and what a test reached is there however it ended.

use std::env;
use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::ptr;
use std::slice;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// The bytes, if the coverage is asked for.
static POINTS: OnceLock<&'static [AtomicU8]> = OnceLock::new();

/// Opens the file, before the first code of the program runs and before any test has a process of
/// its own. Without the file, nothing is noted.
pub(crate) fn open() {
    let Some(path) = env::var_os("ASTERION_COVERAGE") else {
        return;
    };
    let Ok(file) = OpenOptions::new().read(true).write(true).open(path) else {
        return;
    };
    let length = file.metadata().map(|metadata| metadata.len());
    let Some(length) = length.ok().and_then(|length| usize::try_from(length).ok()) else {
        return;
    };
    // SAFETY: a new shared mapping of a file that is open; the system refuses a length of zero.
    let start = unsafe {
        libc::mmap(
            ptr::null_mut(),
            length,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            file.as_raw_fd(),
            0,
        )
    };
    if start == libc::MAP_FAILED {
        return;
    }
    // SAFETY: the mapping has `length` bytes, is never removed, and is only used through atomics,
    // which have the size and the alignment of a byte.
    let points = unsafe { slice::from_raw_parts(start.cast::<AtomicU8>(), length) };
    // It is set once, as this runs once.
    let _is_first = POINTS.set(points);
}

/// Notes that the program came to a point.
pub(crate) fn reached(point: u64) {
    let points = POINTS.get().copied().unwrap_or_default();
    if let Some(byte) = usize::try_from(point)
        .ok()
        .and_then(|point| points.get(point))
    {
        byte.store(1, Ordering::Relaxed);
    }
}
