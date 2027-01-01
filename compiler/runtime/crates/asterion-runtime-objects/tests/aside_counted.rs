//! An object set aside is left out of the counts of objects and bytes until it is taken up.

use std::env;

use asterion_abi::{Kind, LENGTH, SHAPE, Shape, TEXT_BYTES};
use asterion_runtime_objects::{memory, objects};

// [ARC-19]
#[test]
fn setting_a_text_aside_removes_its_bytes_and_taking_it_up_adds_them_again() {
    // SAFETY: this test binary has one test, which sets the variable before any object is made
    // or checked, and no other thread uses the environment meanwhile.
    unsafe { env::set_var("ASTERION_CHECK_OBJECTS", "1") };
    let length = 5_u64;
    let bytes = u64::from(TEXT_BYTES.unsigned_abs()) + length;
    let object = objects::allocate(bytes);
    objects::write_plain_header(object, Kind::Text, 1);
    memory::write(
        object,
        SHAPE,
        Shape {
            kind: Kind::Text,
            tag: 0,
            fields: 0,
        }
        .legacy_word(),
    );
    memory::write(object, LENGTH, length);
    let (alive_before, made_before) = objects::alive();
    let bytes_before = objects::bytes_made();
    objects::set_aside(object);
    let (alive_aside, made_aside) = objects::alive();
    let bytes_aside = objects::bytes_made();
    assert_eq!(
        (alive_aside, made_aside),
        (alive_before - 1, made_before - 1)
    );
    assert_eq!(bytes_aside, bytes_before - bytes);
    objects::take_up(object);
    assert_eq!(objects::alive(), (alive_before, made_before));
    assert_eq!(objects::bytes_made(), bytes_before);
    objects::release(object);
}
