//! Running one test in a process of its own, and stopping one that does not end (MOD-22).
//!
//! The child stops itself when its time is up, because it can say what each of its tasks does. The
//! parent says before that which test still runs, and ends a child that cannot stop itself.

use std::env;
use std::ffi::OsStr;
use std::io;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_fibers::threads;
use asterion_runtime_inspect as inspect;
use asterion_runtime_panics::{console, failure};

use crate::load::Image;
use crate::stopping;

/// The exit code of a test that passed but left objects alive.
const OBJECTS_LEFT: i32 = failure::OBJECTS_LEFT;

/// The seconds that a test may take, unless `ASTERION_TEST_LIMIT` says something else, which
/// `asterion test --time-limit` sets.
const SECONDS: u64 = 60;

/// How much more time than the limit a test gets to say what it does.
const PATIENCE: Duration = Duration::from_secs(5);

/// How much stack the thread that watches one test needs: it only sleeps, formats, and writes.
const WATCHDOG_STACK: usize = 128 * 1024;

/// What the test of this process does now, or nothing.
static NOTED: Mutex<String> = Mutex::new(String::new());

/// The lines below the result of the test of this process.
static REMARKS: Mutex<String> = Mutex::new(String::new());

/// Notes what the test does now, for the message if it does not end.
pub(crate) fn note(text: &str) {
    text.clone_into(&mut NOTED.lock().unwrap_or_else(PoisonError::into_inner));
}

/// Adds a line below the result of the test.
pub(crate) fn remark(text: &str) {
    let mut remarks = REMARKS.lock().unwrap_or_else(PoisonError::into_inner);
    remarks.push_str("\n  ");
    remarks.push_str(text);
}

/// How a test ended.
#[derive(Debug)]
pub(super) enum Ended {
    /// It passed, with the lines below its result.
    Passed(String),
    /// It failed, with this message.
    Failed(String),
}

/// How long a test may take.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limit(Duration);

impl Limit {
    /// The limit for the tests of this run.
    pub(super) fn given() -> Limit {
        limit_of(env::var_os("ASTERION_TEST_LIMIT").as_deref())
    }

    /// When a line says that the test still runs.
    fn notice(self) -> Duration {
        self.0 / 6
    }

    /// What is wrong with a test that took longer.
    fn message(self) -> String {
        let seconds = self.0.as_secs();
        let ending = if seconds == 1 { "" } else { "s" };
        format!("it did not end within {seconds} second{ending}")
    }
}

/// The limit that `ASTERION_TEST_LIMIT` names, or the usual one if it is not set or not a number.
fn limit_of(given: Option<&OsStr>) -> Limit {
    let seconds = given
        .and_then(OsStr::to_str)
        .and_then(|seconds| seconds.parse().ok());
    Limit(Duration::from_secs(seconds.unwrap_or(SECONDS)))
}

/// A test of the program.
#[derive(Debug, Clone, Copy)]
pub(super) struct Test<'name> {
    /// Its module and its name, as the results show them.
    pub(super) name: &'name str,
    /// The address of its code.
    pub(super) function: u64,
}

impl Test<'_> {
    /// Runs the test in a child process.
    pub(super) fn run(self, limit: Limit) -> Ended {
        let mut files = [0; 2];
        // SAFETY: `files` has room for the two descriptors that `pipe2` writes.
        if unsafe { libc::pipe2(files.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return Ended::Failed("cannot start the test".to_owned());
        }
        let [reading, writing] = files;
        // SAFETY: `getpid` has no conditions.
        let parent = unsafe { libc::getpid() };
        // SAFETY: only this thread of the runtime library runs while tests run, so the child can go
        // on with a copy of it.
        let child = unsafe { libc::fork() };
        if child == 0 {
            stopping::end_with(parent, libc::SIGKILL);
            close(reading);
            failure::report_to(writing);
            run_child(self.function, writing, limit);
        }
        close(writing);
        let message = self.follow(reading, limit);
        close(reading);
        if message.is_none() {
            // SAFETY: `child` is a process of this one that nobody has waited for.
            unsafe { libc::kill(child, libc::SIGKILL) };
        }
        let status = wait(child);
        Ended::Failed(match (status, message) {
            (_, None) => limit.message(),
            (Some(0), Some(remarks)) => return Ended::Passed(remarks),
            // The system does not say more, and most often it is this.
            (None, Some(message)) if message.is_empty() => {
                "the system ended the test, as it does when no memory is left".to_owned()
            }
            (_, Some(message)) if message.is_empty() => {
                "the test ended without a message".to_owned()
            }
            (_, Some(message)) => message,
        })
    }

    /// Reads what the child says until it ends, and says on the way that it still runs. `None` if it
    /// did not end.
    fn follow(self, file: i32, limit: Limit) -> Option<String> {
        let start = Instant::now();
        let mut bytes = Vec::new();
        let mut parts = Parts(file);
        if !parts.read_until(start + limit.notice(), &mut bytes) {
            let line = format!(
                "still running: {} ({}s)",
                self.name,
                limit.notice().as_secs()
            );
            console::print_error_line(line.as_bytes());
            if !parts.read_until(start + limit.0 + PATIENCE, &mut bytes) {
                return None;
            }
        }
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// The child: runs the test, and checks that it left no object alive.
fn run_child(function: u64, report: i32, limit: Limit) -> ! {
    threads::enter();
    let watching = thread::Builder::new()
        .stack_size(WATCHDOG_STACK)
        .spawn(move || {
            thread::sleep(limit.0);
            let noted = NOTED.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let text = format!("{}{noted}{}", limit.message(), inspect::text_of_test());
            failure::write_all(report, text.as_bytes());
            // SAFETY: `_exit` ends the process at once.
            unsafe { libc::_exit(failure::FAILED) }
        });
    drop(watching);
    let failed = failure::failed(Image::call(function));
    failure::note_texts();
    if let Some(message) = &failed {
        failure::write_all(report, format!("it failed with {message}").as_bytes());
    }
    if failure::checks_objects()
        && let Some(message) = failure::objects_left()
    {
        failure::write_all(report, message.as_bytes());
        failure::end(OBJECTS_LEFT);
    }
    if failed.is_none() {
        let remarks = REMARKS.lock().unwrap_or_else(PoisonError::into_inner);
        failure::write_all(report, remarks.as_bytes());
    }
    failure::end(i32::from(failed.is_some()))
}

/// What comes from a file, part by part.
struct Parts(i32);

impl Parts {
    /// Adds what comes until the file ends, and gives back whether it did before the time.
    fn read_until(&mut self, end: Instant, bytes: &mut Vec<u8>) -> bool {
        let mut buffer = [0u8; 4096];
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            if !self.comes_within(left) {
                continue;
            }
            // SAFETY: `buffer` is valid for its length, which is what `read` may write.
            let read = unsafe { libc::read(self.0, buffer.as_mut_ptr().cast(), buffer.len()) };
            match usize::try_from(read) {
                Ok(0) => return true,
                Ok(read) => bytes.extend_from_slice(buffer.get(..read).unwrap_or_default()),
                Err(_) if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return true,
            }
        }
    }

    /// Waits at most for `time`, and gives back whether something came or the file ended.
    fn comes_within(&self, time: Duration) -> bool {
        let mut waited = libc::pollfd {
            fd: self.0,
            events: libc::POLLIN,
            revents: 0,
        };
        // One millisecond more, because the rest of the time was cut off.
        let millis = i32::try_from(time.as_millis()).unwrap_or(i32::MAX - 1) + 1;
        // SAFETY: `waited` is one valid description, as the second argument says.
        unsafe { libc::poll(&raw mut waited, 1, millis) > 0 }
    }
}

/// Waits for a child, and gives back its exit code.
fn wait(child: libc::pid_t) -> Option<i32> {
    let mut status = 0;
    // SAFETY: `status` is valid for `waitpid` to write.
    let waited = unsafe { libc::waitpid(child, &raw mut status, 0) };
    (waited == child && libc::WIFEXITED(status)).then(|| libc::WEXITSTATUS(status))
}

fn close(file: i32) {
    // SAFETY: closing a descriptor that this process opened and no longer uses.
    unsafe {
        libc::close(file);
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::time::Duration;

    use super::limit_of;

    // [MOD-22]
    #[test]
    fn a_test_limit_is_its_number_or_the_usual_one() {
        assert_eq!(limit_of(None).0, Duration::from_secs(60));
        assert_eq!(limit_of(Some(OsStr::new("5"))).0, Duration::from_secs(5));
        assert_eq!(
            limit_of(Some(OsStr::new("none"))).0,
            Duration::from_secs(60)
        );
    }
}
