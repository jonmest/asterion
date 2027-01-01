//! Runs the compiled program: first the values outside of functions, then `main` or the tests.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Thread};

use asterion_runtime_fibers::{stack, threads};
use asterion_runtime_io::machine::clock;
use asterion_runtime_objects::reuse;
use asterion_runtime_objects::upward::{self, Upward};
use asterion_runtime_panics::notes::{self, Level};
use asterion_runtime_panics::{console, failure};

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
    clock::start();
    stopping::end_with_asterion();
    coverage::open();
    let image = match load::load() {
        Ok(image) => image,
        Err(problem) => {
            console::print_error_line(format!("error: {problem}").as_bytes());
            failure::end(70)
        }
    };
    if let Err(problem) = image.install_lines() {
        console::print_error_line(format!("error: {problem}").as_bytes());
        failure::end(70)
    }
    let debugging = image.install_debugger();
    asterion_runtime_values::values::set_options_as_objects(debugging);
    let interrupts = if debugging {
        Interrupts::LeftToDebugger
    } else {
        Interrupts::Handled
    };
    if image.header.main != 0 {
        stopping::install(interrupts);
    }
    let has_ended = Arc::new(AtomicBool::new(false));
    let ending = Ending {
        waiting: thread::current(),
        has_ended: Arc::clone(&has_ended),
    };
    let program = thread::Builder::new().stack_size(STACK).spawn(move || {
        let _ending = ending;
        run_image(&image)
    });
    if program.is_ok() {
        // This thread has nothing else to do while the program runs.
        reuse::give_back_until(&has_ended);
    }
    match program.map(thread::JoinHandle::join) {
        Ok(Ok(code)) => failure::end(code),
        Ok(Err(_)) => failure::end(70),
        Err(problem) => {
            let said = "error: the system did not start the main thread, which needs 1 GiB of \
                        addresses for its stack: is there a limit, such as `ulimit -v`?";
            console::print_error_line(format!("{said}: {problem}").as_bytes());
            failure::end(70)
        }
    }
}

/// Wakes the first thread when the one of the program ends, also after a panic of the runtime library.
struct Ending {
    waiting: Thread,
    has_ended: Arc<AtomicBool>,
}

impl Drop for Ending {
    fn drop(&mut self) {
        self.has_ended.store(true, Ordering::Release);
        self.waiting.unpark();
    }
}

fn run_image(image: &Image) -> i32 {
    stack::guard_this_thread();
    let header = image.header;
    if header.main == 0 {
        Image::call(image.address(header.start));
        return tests::run(image);
    }
    threads::enter();
    Image::call(image.address(header.start));
    let ended = Image::call(image.address(header.main));
    // Connections that the client kept for later requests end with `main`.
    asterion_runtime_http::close_connections();
    stopping::after_main();
    let code = match failure::failed(ended) {
        Some(message) => {
            notes::say(Level::Error, &format!("error: {message}"));
            failure::FAILED
        }
        None => i32::try_from(ended.value).unwrap_or(failure::FAILED),
    };
    if failure::checks_objects()
        && let Some(message) = failure::objects_left()
    {
        console::print_error_line(message.as_bytes());
        return failure::OBJECTS_LEFT;
    }
    failure::note_texts();
    if let Some(message) = failure::objects_made() {
        console::print_error_line(message.as_bytes());
    }
    code
}
