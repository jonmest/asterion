//! How a program ends when something goes wrong: panics, and the check that no object was left.
//!
//! A panic in a request of a web server ends the request, and compiled code unwinds to it (`raise`,
//! PRG-100). Any other panic ends the program, and writes its message at once. If a task runs on this thread, the panic then leaves the
//! task and the thread goes on, so that the other tasks run their deferred code before the program
//! ends (EFF-35); `limit` says for how long. Otherwise the program ends right away.

use std::env;
use std::ffi::{OsStr, OsString, c_void};
use std::fs::OpenOptions;
use std::io::Write;
use std::mem;
use std::process;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use asterion_abi::PANICKED as PANICKED_SIGNAL;
use asterion_runtime_fibers::fibers::{self, Caught};
use asterion_runtime_fibers::frames::{self, Frame};
use asterion_runtime_fibers::interrupted::Interrupted;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_values::text;

use crate::console::Lost;
use crate::requests::{self, Panicked, Running};
use crate::trace::{self, From};
use crate::{caught, console, limit};

/// The exit code of a program that panicked (PRG-05).
pub const PANICKED: i32 = 101;

/// The exit code of a program that failed: a failure that no handler of the program caught ended
/// `main` (PRG-05).
pub const FAILED: i32 = 1;

/// The exit code of a program that left objects alive while they were checked.
pub const OBJECTS_LEFT: i32 = 3;

/// The file that a test sends the message of its panic to, or -1 outside of tests.
static TEST_PIPE: AtomicI32 = AtomicI32::new(-1);

/// In a program that is built for a debugger, the address of a function of the program that does
/// nothing, in which the debugger stops after a panic, or 0 (PRG-76). It gets the message, which the
/// debugger finds in the registers.
static STOP: AtomicU64 = AtomicU64::new(0);

/// Has the function at this address called after a panic is written.
pub fn stop_with(function: u64) {
    STOP.store(function, Ordering::Relaxed);
}

/// Whether the program runs its tests.
static IN_TESTS: AtomicBool = AtomicBool::new(false);

/// Notes that the program runs its tests, and not `main`.
pub fn run_tests() {
    IN_TESTS.store(true, Ordering::Relaxed);
    // Each test runs in a child that inherits these, so read them before it starts.
    let _ = check_objects();
    let _ = count_texts();
}

/// Whether the program runs its tests, which a panic in a request ends.
pub fn in_tests() -> bool {
    IN_TESTS.load(Ordering::Relaxed)
}

/// Sends the message of a later panic to this file instead of standard error.
pub fn report_to(file: i32) {
    TEST_PIPE.store(file, Ordering::Relaxed);
}

/// Stops the program with a message (EXP-34).
pub fn panic(message: &str) -> ! {
    caught::leave(message);
    console::flush().ok();
    write_panic(message.as_bytes(), From::Call(Frame::here()));
    go_on()
}

/// Goes on with a panic whose message is written: out of the task that runs on this thread, whose
/// scheduler then ends its scopes, or, if none runs, to the end of the program.
pub fn go_on() -> ! {
    if fibers::runs_task() {
        limit::start();
        fibers::leave_task();
    }
    end(PANICKED)
}

/// Stops the program with a message about all of its tasks, which lists no calls: no code of the
/// program stopped it.
pub fn panic_of_all(message: &str) -> ! {
    caught::leave(message);
    console::flush().ok();
    write_panic(message.as_bytes(), From::Nowhere);
    go_on()
}

/// Writes a panic with the calls of `from`, if it is the first one: for a test to the program that
/// runs the tests, and otherwise to standard error.
fn write_panic(message: &[u8], from: From) {
    let pipe = TEST_PIPE.load(Ordering::Relaxed);
    if pipe >= 0 {
        trace::write(pipe, ["", ""], message, from);
    } else {
        trace::write(2, ["panic: ", "\n"], message, from);
    }
    stop_for_debugger(message);
}

/// Stops in the debugger that runs the program, if one does (PRG-76).
fn stop_for_debugger(message: &[u8]) {
    let stop = STOP.load(Ordering::Relaxed);
    if stop != 0 {
        let stop = memory::pointer::<u8>(stop).cast_const();
        // SAFETY: the address is that of a function in the image of the program, with the C calling
        // convention, which `load` found there. It has no parameters, and what a caller passes to
        // such a function stays in registers that it need not keep.
        let stop: extern "C" fn(*const u8, usize) -> Pair = unsafe { mem::transmute(stop) };
        stop(message.as_ptr(), message.len());
    }
}

/// Stops the program with a message from a signal handler, whose third argument is `context`. It
/// writes the message with `write` only.
/// Before it, it writes the text that waits in standard output, as `panic` does. The lock of
/// standard output can be taken again by the thread that holds it, so this does not wait forever.
pub fn panic_from_signal(message: &'static [u8], context: *const c_void) -> ! {
    if !frames::is_walking() {
        caught::leave_from_signal(message);
        console::flush().ok();
    }
    let call = Interrupted::from_signal(context).and_then(|interrupted| interrupted.call);
    let from = call.map_or(From::Nowhere, From::FullStack);
    write_panic(message, from);
    if fibers::runs_task() {
        // These use only what a signal handler may use, and the thread goes on elsewhere.
        caught::allow_faults();
        limit::start();
        fibers::leave_task();
    }
    limit::end_now()
}

/// A panic of compiled code with a message: inside `catch_panic` or a request, gives back the
/// message as new text, which the compiled code passes on with the stop signal `PANICKED` (MOD-30,
/// PRG-100). Otherwise it ends the program.
#[must_use]
pub fn raise(message: &str) -> u64 {
    match caught::now() {
        Caught::Test => {}
        Caught::Request => keep_for_request(message),
        Caught::No => panic(message),
    }
    text::new(message)
}

/// What gives the request that runs, for a panic in it.
type FindRequest = fn() -> Option<Running>;

static REQUEST: OnceLock<FindRequest> = OnceLock::new();

/// Has `find` say which request runs. There is only one such function.
pub fn find_requests_with(find: FindRequest) {
    REQUEST.get_or_init(|| find);
}

/// Keeps a panic that ends a request for the log of the program, with its calls (PRG-100). Each one is
/// kept, unlike those that end the program.
fn keep_for_request(message: &str) {
    let calls = trace::listed_from(Frame::here());
    let message = trace::without_place(message, &calls);
    let running = REQUEST.get().and_then(|find| find());
    requests::note(Panicked::new(running, message, &calls));
    stop_for_debugger(message.as_bytes());
}

/// `raise` as the result of a function that gives back a value and a stop signal: the message with
/// the signal `PANICKED`.
#[must_use]
pub fn raised(message: &str) -> Pair {
    Pair {
        value: raise(message),
        status: PANICKED_SIGNAL,
    }
}

/// `raise` with the place in the code, if it has one.
#[must_use]
pub fn raise_at(message: &str, place: u64) -> u64 {
    if place == 0 {
        return raise(message);
    }
    raise(&format!("{message}\n  {}", text::string(place)))
}

/// The message of a failure that ended `main` or a test, from what its function gave back: a
/// stop signal, with the text of the failure as the value (ARC-26). The text is let go of.
#[must_use]
pub fn failed(ended: Pair) -> Option<String> {
    if ended.status == 0 {
        return None;
    }
    if ended.status == PANICKED_SIGNAL {
        // Only code inside `catch_panic` or a request unwinds, so this does not happen; if it did,
        // it is a panic.
        let message = if ended.value == 0 {
            String::new()
        } else {
            text::string(ended.value)
        };
        panic(&message)
    }
    let message = text::string(ended.value);
    objects::release(ended.value);
    Some(message)
}

/// What to do before the process ends, for the parts of the runtime library that asked for it.
static AT_END: Mutex<Vec<AtEnd>> = Mutex::new(Vec::new());

/// Something that is put back before the program ends.
type AtEnd = fn();

/// Has `last` called before the process ends, however it does, except at once by a second signal. Asking for the
/// same function again does nothing.
pub fn at_end(last: fn()) {
    let mut all = AT_END.lock().unwrap_or_else(PoisonError::into_inner);
    if !all.iter().any(|known| ptr::fn_addr_eq(*known, last)) {
        all.push(last);
    }
}

/// Does what was asked for with `at_end`, and writes the panics of requests that no log has.
pub fn last_things() {
    requests::write_left();
    let all = AT_END
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    for last in all {
        last();
    }
}

/// Ends the process after writing everything that waits. If that fails, a program that would have
/// ended well does not (PRG-11).
pub fn end(code: i32) -> ! {
    let written = console::flush();
    last_things();
    match written {
        Err(lost) if code == 0 => end_without_output(lost),
        Ok(()) | Err(_) => process::exit(code),
    }
}

/// Ends the process because text for the standard output was lost (PRG-11).
pub fn end_without_output(lost: Lost) -> ! {
    match lost {
        Lost::Closed => end_by(libc::SIGPIPE),
        Lost::Failed => process::exit(FAILED),
    }
}

/// Ends the process by `signal`, as its default action does, after writing what waits.
pub fn end_by(signal: i32) -> ! {
    console::flush().ok();
    // SAFETY: the default action of the signal, which ends the process.
    unsafe { libc::signal(signal, libc::SIG_DFL) };
    // SAFETY: an all-zero `sigset_t` is a valid value, which `sigemptyset` sets anew.
    let mut set: libc::sigset_t = unsafe { mem::zeroed() };
    // SAFETY: `set` is valid for writing.
    unsafe { libc::sigemptyset(&raw mut set) };
    // SAFETY: `set` was made empty above.
    unsafe { libc::sigaddset(&raw mut set, signal) };
    // SAFETY: `pthread_sigmask` changes the mask of the calling thread only.
    unsafe { libc::pthread_sigmask(libc::SIG_UNBLOCK, &raw const set, ptr::null_mut()) };
    // SAFETY: sends the signal to this thread, which no longer blocks it.
    unsafe { libc::raise(signal) };
    // SAFETY: `_exit` ends the process at once, should the signal not have done so.
    unsafe { libc::_exit(128 + signal) }
}

/// What `ASTERION_CHECK_OBJECTS` says, read once because nothing in a program changes its environment.
fn check_objects() -> Option<&'static OsStr> {
    static VALUE: OnceLock<Option<OsString>> = OnceLock::new();
    VALUE
        .get_or_init(|| env::var_os("ASTERION_CHECK_OBJECTS"))
        .as_deref()
}

/// Whether the objects are checked at the end, because `ASTERION_CHECK_OBJECTS` is set.
#[must_use]
pub fn checks_objects() -> bool {
    check_objects().is_some_and(|value| value != "0")
}

/// The message about objects that are still alive, if there are any.
#[must_use]
pub fn objects_left() -> Option<String> {
    let (alive, made) = objects::alive();
    let thrown = caught::thrown_away();
    if thrown != 0 {
        // A panic that could not unwind, such as running out of stack, threw its code away with
        // what it owned (decision 0029).
        if alive != 0 {
            let note = format!(
                "note: {thrown} caught panics threw their code away, so {alive} objects that \
                 it left are not counted"
            );
            console::print_error_line(note.as_bytes());
        }
        return None;
    }
    (alive != 0).then(|| format!("objects still alive: {alive} of {made}"))
}

/// The number of objects made, when objects are counted with `ASTERION_CHECK_OBJECTS=1` and none
/// are alive: what the check writes at the end of a program that let go of every object. A second line has the blocks
/// that the runtime library took for itself.
#[must_use]
pub fn objects_made() -> Option<String> {
    if check_objects() != Some(OsStr::new("1")) {
        return None;
    }
    let (alive, made) = objects::alive();
    if alive != 0 {
        return None;
    }
    let bytes = objects::bytes_made();
    let (blocks, of_blocks) = objects::blocks_made();
    Some(format!(
        "objects made: {made}, with {bytes} bytes\nblocks made: {blocks}, with {of_blocks} bytes"
    ))
}

/// Adds a line to the file that `ASTERION_COUNT_TEXTS` names, with how many texts of this process had at most 7 bytes, 8
/// to 16, 17 to 32, and more. One file is for many programs, which can end at the same time. They are only counted while
/// objects are checked.
pub fn note_texts() {
    let Some(path) = count_texts() else {
        return;
    };
    let [seven, sixteen, thirty_two, more] = objects::texts();
    let line = format!("{seven} {sixteen} {thirty_two} {more}\n");
    let noted = OpenOptions::new().append(true).create(true).open(path);
    if let Err(error) = noted.and_then(|mut file| file.write_all(line.as_bytes())) {
        let message = format!("the lengths of texts could not be written: {error}");
        console::print_error_line(message.as_bytes());
    }
}

/// The file that `ASTERION_COUNT_TEXTS` names, read once because nothing in a program changes its environment.
fn count_texts() -> Option<&'static OsStr> {
    static VALUE: OnceLock<Option<OsString>> = OnceLock::new();
    VALUE
        .get_or_init(|| env::var_os("ASTERION_COUNT_TEXTS"))
        .as_deref()
}

/// Writes all bytes to a file that the process has open.
pub fn write_all(file: i32, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        // SAFETY: `bytes` is a valid slice, and `write` reads at most its length from it.
        let written = unsafe { libc::write(file, bytes.as_ptr().cast(), bytes.len()) };
        let Ok(written) = usize::try_from(written) else {
            return;
        };
        bytes = bytes.get(written..).unwrap_or_default();
    }
}
