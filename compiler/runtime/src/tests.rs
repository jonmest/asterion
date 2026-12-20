//! Runs the tests of a program, each in a process of its own, so that a test that panics ends only
//! itself. The output is that of the JavaScript target: a line for each test, and then the count.

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::console;
use crate::failure;
use crate::load::Image;
use crate::text;

/// The exit code of a test that passed but left objects alive.
const OBJECTS_LEFT: i32 = failure::OBJECTS_LEFT;

/// Whether the program runs its tests.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Whether the program runs its tests, which do not write the failures of request functions.
pub(crate) fn running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

/// Runs all tests and gives back the exit code.
pub(crate) fn run(image: &Image) -> i32 {
    RUNNING.store(true, Ordering::Relaxed);
    let header = image.header;
    let mut passed = 0;
    for test in 0..header.test_count {
        let entry = header.tests + test * 24;
        let module = text::string(image.word(entry));
        let name = text::string(image.word(entry + 8));
        let function = image.word(entry + 16);
        match run_one(function) {
            None => {
                println!("ok {module}: {name}");
                passed += 1;
            }
            Some(message) => println!("failed {module}: {name}: {message}"),
        }
    }
    println!("{passed} of {} tests passed", header.test_count);
    io::stdout().flush().ok();
    i32::from(passed != header.test_count)
}

/// Runs one test in a child process, and gives back the message of its failure.
fn run_one(function: u64) -> Option<String> {
    console::flush();
    let mut files = [0; 2];
    // SAFETY: `files` has room for the two descriptors that `pipe` writes.
    if unsafe { libc::pipe(files.as_mut_ptr()) } != 0 {
        return Some("cannot start the test".to_owned());
    }
    let [reading, writing] = files;
    // SAFETY: only this thread of the runtime library runs while tests run, so the child can go on
    // with a copy of it.
    let child = unsafe { libc::fork() };
    if child == 0 {
        close(reading);
        failure::report_to(writing);
        run_child(function, writing);
    }
    close(writing);
    let message = read_all(reading);
    close(reading);
    let status = wait(child);
    match status {
        Some(0) => None,
        Some(_) | None if !message.is_empty() => Some(message),
        Some(_) | None => Some("the test ended without a message".to_owned()),
    }
}

/// The child: runs the test, and checks that it left no object alive.
fn run_child(function: u64, report: i32) -> ! {
    let failed = failure::failed(Image::call(function));
    if let Some(message) = &failed {
        failure::write_all(report, format!("it failed with {message}").as_bytes());
    }
    if failure::checks_objects()
        && let Some(message) = failure::objects_left()
    {
        failure::write_all(report, message.as_bytes());
        failure::end(OBJECTS_LEFT);
    }
    failure::end(i32::from(failed.is_some()))
}

fn read_all(file: i32) -> String {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        // SAFETY: `buffer` is valid for its length, which is what `read` may write.
        let read = unsafe { libc::read(file, buffer.as_mut_ptr().cast(), buffer.len()) };
        let Ok(read) = usize::try_from(read) else {
            break;
        };
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(buffer.get(..read).unwrap_or_default());
    }
    String::from_utf8_lossy(&bytes).into_owned()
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
