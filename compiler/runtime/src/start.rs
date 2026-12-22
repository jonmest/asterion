//! Runs the compiled program: first the values outside of functions, then `main` or the tests.

use std::thread;

use asterion_runtime_fibers::{stack, threads};
use asterion_runtime_objects::upward::{self, Upward};
use asterion_runtime_panics::failure;

use crate::coverage;
use crate::freeing;
use crate::load::{self, Image};
use crate::stopping::{self, Interrupts};
use crate::tests;

/// The size of the stack of the program. Only the pages that it uses take memory.
const STACK: usize = 1 << 30;

/// Loads and runs the program, and ends the process.
pub(crate) fn run() -> ! {
    // Before anything else: the lower parts of the runtime library panic and tell the tasks
    // through these.
    upward::install(Upward {
        panic: failure::panic,
        panic_from_signal: failure::panic_from_signal,
        calls: threads::calls_here,
        native_freed: freeing::freed,
    });
    stopping::end_with_asterion();
    coverage::open();
    let image = match load::load() {
        Ok(image) => image,
        Err(problem) => {
            eprintln!("error: {problem}");
            failure::end(70)
        }
    };
    image.install_lines();
    let interrupts = if image.install_debugger() {
        Interrupts::LeftToDebugger
    } else {
        Interrupts::Handled
    };
    if image.header.main != 0 {
        stopping::install(interrupts);
    }
    let program = thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || run_image(&image));
    match program.map(thread::JoinHandle::join) {
        Ok(Ok(code)) => failure::end(code),
        Ok(Err(_)) | Err(_) => failure::end(70),
    }
}

fn run_image(image: &Image) -> i32 {
    stack::guard_this_thread();
    threads::enter();
    let header = image.header;
    Image::call(image.address(header.start));
    if header.main == 0 {
        return tests::run(image);
    }
    let ended = Image::call(image.address(header.main));
    // Connections that the client kept for later requests end with `main`.
    asterion_runtime_http::close_connections();
    if stopping::after_main(ended) {
        return 0;
    }
    let code = match failure::failed(ended) {
        Some(message) => {
            eprintln!("error: {message}");
            failure::FAILED
        }
        None => i32::try_from(ended.value).unwrap_or(failure::FAILED),
    };
    if failure::checks_objects()
        && let Some(message) = failure::objects_left()
    {
        eprintln!("{message}");
        return failure::OBJECTS_LEFT;
    }
    if let Some(message) = failure::objects_made() {
        eprintln!("{message}");
    }
    code
}
