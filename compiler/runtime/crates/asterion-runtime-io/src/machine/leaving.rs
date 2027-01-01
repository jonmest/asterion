//! What a program still owes others when it ends. A server that works for a task that was cancelled is told to stop
//! beside the other tasks (PRG-127), and a program that ends right after that would never say it: the
//! statement of somebody who pressed Ctrl-C would go on, and be kept.

use std::sync::Once;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_panics::failure;

/// How long a program that ends waits until all of it was said.
const LONGEST: Duration = Duration::from_secs(1);

/// How much is open.
static OPEN: AtomicUsize = AtomicUsize::new(0);

/// Whether `settle` was given to `failure::at_end` already.
static REGISTERED: Once = Once::new();

/// Something that others have to hear if it ends early. The end of the program waits until none is left, so it goes along to
/// whatever tells them. It is made before the work begins, because a task that is cancelled drops its work later.
pub struct Owed(());

impl Owed {
    /// Counts one more, until it is dropped.
    #[must_use]
    pub fn begin() -> Owed {
        REGISTERED.call_once(|| failure::at_end(settle));
        OPEN.fetch_add(1, Ordering::SeqCst);
        Owed(())
    }
}

impl Drop for Owed {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Waits until everything was said.
fn settle() {
    until(LONGEST, || OPEN.load(Ordering::SeqCst) == 0);
}

/// Waits until something is so, for at most `limit`, and says whether it is.
pub(crate) fn until(limit: Duration, is_so: impl Fn() -> bool) -> bool {
    let end = Instant::now() + limit;
    let mut pause = Duration::from_millis(1);
    while !is_so() {
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(50));
    }
    true
}
