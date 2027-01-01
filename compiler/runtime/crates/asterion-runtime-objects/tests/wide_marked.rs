//! A count that is one too low on a wide object names the freed-object mark under
//! `ASTERION_CHECK_OBJECTS=2`.

use std::env;
use std::ffi::c_void;

use asterion_abi::{Kind, MAX_FIELDS, Shape, allocation_bytes};
use asterion_runtime_objects::objects;
use asterion_runtime_objects::upward::{Upward, install};

fn stop(message: &str) -> ! {
    std::panic::resume_unwind(Box::new(message.to_owned()));
}

fn stop_from_signal(message: &'static [u8], _: *const c_void) -> ! {
    let message = String::from_utf8_lossy(message).into_owned();
    std::panic::resume_unwind(Box::new(message));
}

fn calls(_: &mut [u64]) -> usize {
    0
}

fn native_freed(_: u64) {}

// [ARC-19]
#[test]
#[should_panic(expected = "the reference count of an object changed after it was freed")]
fn a_freed_wide_object_reports_that_it_was_freed() {
    install(Upward {
        panic: stop,
        panic_from_signal: stop_from_signal,
        calls,
        native_freed,
    });
    // SAFETY: this test binary has one test, which sets the variable before any object is made
    // or checked, and no other thread uses the environment meanwhile.
    unsafe { env::set_var("ASTERION_CHECK_OBJECTS", "2") };
    let fields = MAX_FIELDS + 1;
    let object = objects::allocate(allocation_bytes(fields));
    let shape = Shape {
        kind: Kind::Fields,
        tag: 0,
        fields,
    };
    objects::write_header(object, shape, 0);
    objects::release(object);
    objects::release(object);
}
