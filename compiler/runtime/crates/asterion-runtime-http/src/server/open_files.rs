//! How many files the program may have open: each connection of a server is one.

use std::sync::Once;

/// Raises the number of files that the program may have open to the most that the system allows
/// it, once, as Node does. The usual number, 1024, is less than a server has connections.
pub(super) fn allow_more() {
    static DONE: Once = Once::new();
    DONE.call_once(|| {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: `limit` is a limit that the system may write.
        let read = unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut limit) };
        if read != 0 || limit.rlim_cur >= limit.rlim_max {
            return;
        }
        limit.rlim_cur = limit.rlim_max;
        // SAFETY: `limit` is a limit, which the system only reads. If it refuses, the limit stays.
        unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raw const limit) };
    });
}
