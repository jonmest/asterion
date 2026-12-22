//! How a compiled program is stored in the executable.
//!
//! The executable is the start program of the runtime library, followed by the image of the
//! compiled program and a trailer. When the program starts, the runtime library finds the trailer at
//! the end of its own file, maps the image into memory, fills in the addresses that only it knows,
//! and runs the code.
//!
//! The image starts with a header of one page. Then come the code and then the data, each starting
//! at a page, whose size depends on the machine ([`Machine::page`](crate::Machine::page)). The code refers to the data and to itself by distances, so these need no change. The
//! runtime library fills in two things: the table of its own functions, which the code calls through,
//! and the words in the data that hold addresses in the image, which the image lists as fixups.

/// The first bytes of an image. The number at its end changes when the form of objects or of a part
/// of the image does, so that a runtime library of another version is refused.
pub const IMAGE_MAGIC: u64 = u64::from_le_bytes(*b"ASTIMG01");

/// The first bytes of a trailer.
pub const TRAILER_MAGIC: u64 = u64::from_le_bytes(*b"ASTEND01");

/// The size of the header, in bytes. The rest of its page is zero.
pub const HEADER_SIZE: usize = 19 * 8;

/// The size of the trailer, in bytes.
pub const TRAILER_SIZE: usize = 4 * 8;

/// The start of an image. All offsets count from the start of the image. Every field is a
/// little-endian word of 8 bytes, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Header {
    /// Where the code starts.
    pub code: u64,
    /// The length of the code, in bytes.
    pub code_size: u64,
    /// Where the data starts.
    pub data: u64,
    /// The length of the data, in bytes.
    pub data_size: u64,
    /// Where the table of the functions of the runtime library is, in the order of
    /// [`RuntimeFunction::ALL`](crate::RuntimeFunction::ALL).
    pub table: u64,
    /// How many functions the table has.
    pub table_size: u64,
    /// Where the list of fixups is: words that each give the place of a word in the image that holds
    /// an offset in the image, to which the address of the image is added.
    pub fixups: u64,
    /// How many fixups there are.
    pub fixup_count: u64,
    /// The function that computes the values outside of functions, in their order.
    pub start: u64,
    /// The function `main`, or zero if the program has none.
    pub main: u64,
    /// Where the list of tests is: three words for each, the module and the name as text objects,
    /// and the function.
    pub tests: u64,
    /// How many tests there are.
    pub test_count: u64,
    /// Where the static objects are, which are never freed.
    pub statics: u64,
    /// The length of the static objects, in bytes.
    pub statics_size: u64,
    /// Where the table of the lines is: the function, the file, and the line of all code
    /// ([`Lines`](crate::Lines)).
    pub lines: u64,
    /// The length of the table of the lines, in bytes.
    pub lines_size: u64,
    /// One if the program can make a profile of itself, so that samples of its objects are taken,
    /// and zero otherwise.
    pub is_profiled: u64,
    /// In a program that is built for a debugger, the function that does nothing, which the runtime
    /// library calls after it wrote a panic, and otherwise zero (PRG-76).
    pub panicked: u64,
}

impl Header {
    /// The header as bytes, starting with [`IMAGE_MAGIC`].
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let words = [
            IMAGE_MAGIC,
            self.code,
            self.code_size,
            self.data,
            self.data_size,
            self.table,
            self.table_size,
            self.fixups,
            self.fixup_count,
            self.start,
            self.main,
            self.tests,
            self.test_count,
            self.statics,
            self.statics_size,
            self.lines,
            self.lines_size,
            self.is_profiled,
            self.panicked,
        ];
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    /// The header at the start of `bytes`, if they start with [`IMAGE_MAGIC`].
    #[must_use]
    pub fn read(bytes: &[u8]) -> Option<Header> {
        let mut words = bytes.chunks_exact(8).map(word);
        if words.next()?? != IMAGE_MAGIC {
            return None;
        }
        let mut next = || words.next().flatten();
        Some(Header {
            code: next()?,
            code_size: next()?,
            data: next()?,
            data_size: next()?,
            table: next()?,
            table_size: next()?,
            fixups: next()?,
            fixup_count: next()?,
            start: next()?,
            main: next()?,
            tests: next()?,
            test_count: next()?,
            statics: next()?,
            statics_size: next()?,
            lines: next()?,
            lines_size: next()?,
            is_profiled: next()?,
            panicked: next()?,
        })
    }
}

/// The end of the executable, which says where the image is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trailer {
    /// Where the image starts in the file. It is a multiple of the size of a page.
    pub image: u64,
    /// The length of the image, in bytes.
    pub size: u64,
    /// What the image expects of the runtime library: its [`FINGERPRINT`](crate::FINGERPRINT).
    pub fingerprint: u64,
}

impl Trailer {
    /// The trailer as bytes, starting with [`TRAILER_MAGIC`].
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let words = [TRAILER_MAGIC, self.image, self.size, self.fingerprint];
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    /// The trailer in `bytes`, if they start with [`TRAILER_MAGIC`].
    #[must_use]
    pub fn read(bytes: &[u8]) -> Option<Trailer> {
        let mut words = bytes.chunks_exact(8).map(word);
        if words.next()?? != TRAILER_MAGIC {
            return None;
        }
        let mut next = || words.next().flatten();
        Some(Trailer {
            image: next()?,
            size: next()?,
            fingerprint: next()?,
        })
    }
}

/// A little-endian word.
fn word(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::{HEADER_SIZE, Header, TRAILER_SIZE, Trailer};

    #[test]
    fn headers_and_trailers_survive_their_bytes() {
        let header = Header {
            code: 4096,
            main: 4200,
            test_count: 3,
            ..Header::default()
        };
        let bytes = header.bytes();
        assert_eq!(bytes.len(), HEADER_SIZE);
        assert_eq!(Header::read(&bytes), Some(header));
        let trailer = Trailer {
            image: 8192,
            size: 12288,
            fingerprint: 9,
        };
        let bytes = trailer.bytes();
        assert_eq!(bytes.len(), TRAILER_SIZE);
        assert_eq!(Trailer::read(&bytes), Some(trailer));
        assert_eq!(Trailer::read(&[0; TRAILER_SIZE]), None);
    }
}
