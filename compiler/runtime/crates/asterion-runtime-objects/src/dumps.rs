//! Memory that the file about a crash leaves out. A program reserves far more address space than it
//! uses, and the system writes all of it when the program crashes: more than 60 GB of zeros, for
//! minutes, in which the program looks as if it hangs.

/// Leaves `length` bytes from `start` out of what the system writes when this process crashes. The
/// range is part of a mapping of this process and starts at a page. If the system refuses, only a
/// crash takes longer.
pub fn leave_out(start: *mut u8, length: usize) {
    // SAFETY: the advice changes only what the system writes after a crash.
    unsafe { libc::madvise(start.cast(), length, libc::MADV_DONTDUMP) };
}
