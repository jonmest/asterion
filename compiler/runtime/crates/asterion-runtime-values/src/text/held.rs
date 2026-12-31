//! A text for the program that Rust code has first.

use std::fmt;
use std::mem;
use std::ops::Deref;
use std::str;

use asterion_runtime_objects::objects;

use crate::text::base;

/// A text that Rust code makes for the program, such as one that a database sent. It is an object of the program from the
/// start, so giving it to the program copies nothing.
///
/// Until then nobody else has a reference to it. So another thread can take it over as any other value of Rust, and
/// its count does not need to be one for several tasks. A program that ends meanwhile did not forget it: it counts as an
/// object of the program only when the program has it.
pub struct HeldText(u64);

impl HeldText {
    /// The text of these bytes, or `None` if they are not UTF-8.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<HeldText> {
        str::from_utf8(bytes).ok().map(HeldText::from)
    }

    /// The object of the text, for the program.
    #[must_use]
    pub fn given(self) -> u64 {
        let text = self.0;
        // The reference goes to the caller.
        mem::forget(self);
        objects::take_up(text);
        text
    }
}

impl From<&str> for HeldText {
    fn from(text: &str) -> HeldText {
        let text = base::new(text);
        objects::set_aside(text);
        HeldText(text)
    }
}

impl From<String> for HeldText {
    fn from(text: String) -> HeldText {
        HeldText::from(text.as_str())
    }
}

impl Drop for HeldText {
    fn drop(&mut self) {
        objects::take_up(self.0);
        objects::release(self.0);
    }
}

impl Deref for HeldText {
    type Target = str;

    fn deref(&self) -> &str {
        base::as_str(self.0)
    }
}

/// Another text, because the count of this one is for one owner.
impl Clone for HeldText {
    fn clone(&self) -> HeldText {
        HeldText::from(&**self)
    }
}

impl PartialEq for HeldText {
    fn eq(&self, other: &HeldText) -> bool {
        **self == **other
    }
}

impl fmt::Display for HeldText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, formatter)
    }
}

impl fmt::Debug for HeldText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, formatter)
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use asterion_runtime_objects::objects;

    use super::HeldText;
    use crate::text::as_str;

    // [ARC-19]
    #[test]
    fn a_text_goes_from_another_thread_to_the_program_with_one_reference() {
        let made = thread::spawn(|| HeldText::from_bytes("é".as_bytes()).unwrap());
        let held = made.join().unwrap();
        let other = held.clone();
        assert_eq!(held, other);
        let text = held.given();
        assert_eq!((as_str(text), objects::count(text)), ("é", 1));
        drop(other);
        assert_eq!(as_str(text), "é");
        objects::release(text);
    }

    // [ARC-19]
    #[test]
    fn a_text_that_the_program_never_gets_is_freed() {
        if cfg!(miri) {
            // It gives other memory each time, and finds by itself what is not freed.
            return;
        }
        let held = HeldText::from("a text that nobody wants");
        let place = held.0;
        drop(held);
        // A thread takes the block that it freed last.
        let next = HeldText::from("a text of the same size!");
        assert_eq!(next.0, place);
    }

    // [TYP-49]
    #[test]
    fn bytes_that_are_no_text_give_none() {
        assert_eq!(HeldText::from_bytes(&[b'a', 0xff]), None);
        assert_eq!(HeldText::from_bytes(&[0xc3]), None);
        assert_eq!(HeldText::from_bytes(&[]).as_deref(), Some(""));
    }
}
