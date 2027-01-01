//! What compiled code calls for panics: of the program, and of overflow, division by zero, and a
//! missing element.

use asterion_abi::NumberType;
use asterion_runtime_fibers::fibers::Caught;
use asterion_runtime_fibers::frames::Frame;
use asterion_runtime_objects::objects;
use asterion_runtime_panics::{caught, failure, trace};
use asterion_runtime_values::text;

pub(crate) extern "C" fn ast_panic(message: u64) -> u64 {
    if caught::now() == Caught::Test {
        objects::retain(message);
        return message;
    }
    failure::raise(&text::string(message))
}

pub(crate) extern "C" fn ast_failed_in_test(text: u64) -> u64 {
    let calls = trace::listed_from(Frame::here());
    text::new(&format!("{}{calls}", text::string(text)))
}

pub(crate) extern "C" fn ast_overflow(number: u64, place: u64) -> u64 {
    let number = NumberType::from_code(number);
    let name = number.map_or("?", NumberType::name);
    let (smallest, largest) = number.and_then(NumberType::range).unwrap_or_default();
    // The code does not say on which side the result is, so the message has both.
    failure::raise_at(
        &format!(
            "the result is too large or too small for `{name}`, which goes from {smallest} to {largest}"
        ),
        place,
    )
}

pub(crate) extern "C" fn ast_division_by_zero(place: u64) -> u64 {
    failure::raise_at("division by zero", place)
}

pub(crate) extern "C" fn ast_no_element(position: u64, length: u64, place: u64) -> u64 {
    let count = if length == 1 {
        "1 element".to_owned()
    } else {
        format!("{length} elements")
    };
    failure::raise_at(
        &format!("there is no element at position {position} in an array with {count}"),
        place,
    )
}
