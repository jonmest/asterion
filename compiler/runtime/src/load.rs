//! Finds the image of the compiled program at the end of the executable, and maps it.

use std::fmt;
use std::fs::File;
use std::hint;
use std::io;
use std::mem;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;
use std::ptr;
use std::slice;

use asterion_abi::{HEADER_SIZE, Header, RuntimeFunction, StartMark, TRAILER_SIZE, Trailer};
use asterion_runtime_fibers::interrupted;
use asterion_runtime_inspect as inspect;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{entries, memory};
use asterion_runtime_panics::{failure, trace};

use crate::table::{TABLE, Table};

/// What tells the compiler which version of the runtime library this is.
static MARK: StartMark = StartMark::HERE;

/// A compiled program in memory.
pub(crate) struct Image {
    /// Where it starts.
    base: u64,
    /// Its header.
    pub(crate) header: Header,
    /// The length of the image, as its trailer says.
    size: u64,
}

/// Why the image could not be loaded.
#[derive(Debug)]
pub(crate) enum Problem {
    /// The executable could not be read.
    Read(io::Error),
    /// There is no image at its end.
    NoImage,
    /// The image expects other functions of the runtime library.
    OtherRuntime,
    /// The image could not be mapped into memory.
    Map(io::Error),
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Read(error) => write!(formatter, "cannot read the program: {error}"),
            Problem::NoImage => write!(formatter, "the program contains no compiled code"),
            Problem::OtherRuntime => write!(formatter, "the program needs another runtime library"),
            Problem::Map(error) => write!(formatter, "cannot load the program: {error}"),
        }
    }
}

/// Loads the image at the end of this executable.
pub(crate) fn load() -> Result<Image, Problem> {
    let file = File::open("/proc/self/exe").map_err(Problem::Read)?;
    let length = file.metadata().map_err(Problem::Read)?.len();
    let trailer = read_trailer(&file, length)?;
    // The compiler looks for the mark in the file, so it has to stay there.
    if trailer.fingerprint != hint::black_box(&MARK).fingerprint() {
        return Err(Problem::OtherRuntime);
    }
    let page = page_size()?;
    check_trailer(&trailer, length, page)?;
    let mut header_bytes = [0; HEADER_SIZE];
    file.read_exact_at(&mut header_bytes, trailer.image)
        .map_err(Problem::Read)?;
    let header = Header::read(&header_bytes).ok_or(Problem::NoImage)?;
    check_header(&header, trailer.size, page)?;
    let by_system = mapped(page);
    let base = match by_system {
        Some(base) => base,
        None => map(&file, &trailer)?,
    };
    let image = Image {
        base,
        header,
        size: trailer.size,
    };
    image.link()?;
    image.check_tests()?;
    if by_system.is_none() {
        image.map_code(&file, &trailer)?;
    } else {
        image.protect()?;
    }
    Ok(image)
}

/// The trailer at the end of a file of this length.
fn read_trailer(file: &File, length: u64) -> Result<Trailer, Problem> {
    let size = as_u64(TRAILER_SIZE)?;
    let at = length.checked_sub(size).ok_or(Problem::NoImage)?;
    let mut bytes = [0; TRAILER_SIZE];
    file.read_exact_at(&mut bytes, at).map_err(Problem::Read)?;
    Trailer::read(&bytes).ok_or(Problem::NoImage)
}

/// The size of a page of the system.
fn page_size() -> Result<u64, Problem> {
    // SAFETY: `sysconf` only reads a constant of the system.
    let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    let size = u64::try_from(size).map_err(|_| Problem::NoImage)?;
    (size != 0 && size.is_power_of_two())
        .then_some(size)
        .ok_or(Problem::NoImage)
}

/// Checks that the image starts at a page and fits into the file before the trailer.
fn check_trailer(trailer: &Trailer, file_length: u64, page: u64) -> Result<(), Problem> {
    let header = as_u64(HEADER_SIZE)?;
    let trailer_size = as_u64(TRAILER_SIZE)?;
    let file_end = file_length
        .checked_sub(trailer_size)
        .ok_or(Problem::NoImage)?;
    let image_end = trailer
        .image
        .checked_add(trailer.size)
        .ok_or(Problem::NoImage)?;
    let aligned = page != 0
        && page.is_power_of_two()
        && trailer.image.is_multiple_of(page)
        && trailer.size.is_multiple_of(page);
    let fits = trailer.size >= header && image_end <= file_end;
    (aligned && fits).then_some(()).ok_or(Problem::NoImage)
}

/// Checks that every part of the header lies in the image, without overlaps, and that the
/// functions it names are in the code.
fn check_header(header: &Header, size: u64, page: u64) -> Result<(), Problem> {
    let header_size = as_u64(HEADER_SIZE)?;
    let code_end = checked_range(header.code, header.code_size, size)?;
    let data_end = checked_range(header.data, header.data_size, size)?;
    let aligned = page != 0
        && page.is_power_of_two()
        && header.code >= header_size
        && header.code.is_multiple_of(page)
        && header.data.is_multiple_of(page)
        && header.data >= header.code
        && code_end <= header.data;
    (aligned && data_end <= u64::from(i32::MAX.cast_unsigned()))
        .then_some(())
        .ok_or(Problem::NoImage)?;
    check_tables(header, data_end, code_end)
}

/// Checks the table, static objects, tests, lines, fixups, and entry points of an image.
fn check_tables(header: &Header, data_end: u64, code_end: u64) -> Result<(), Problem> {
    let expected = u64::try_from(RuntimeFunction::ALL.len()).map_err(|_| Problem::NoImage)?;
    let table_bytes = expected.checked_mul(8).ok_or(Problem::NoImage)?;
    let table_size = as_u64(size_of::<Table>())? == table_bytes && header.table_size == expected;
    let table_end = checked_range(header.table, table_bytes, data_end)?;
    let statics_end = checked_range(header.statics, header.statics_size, data_end)?;
    let tests_bytes = header.test_count.checked_mul(24).ok_or(Problem::NoImage)?;
    let tests_end = checked_range(header.tests, tests_bytes, data_end)?;
    let lines_end = checked_range(header.lines, header.lines_size, data_end)?;
    let fixup_bytes = header.fixup_count.checked_mul(8).ok_or(Problem::NoImage)?;
    let _fixups_end = checked_range(header.fixups, fixup_bytes, data_end)?;
    let aligned = header.statics.is_multiple_of(8)
        && header.statics_size.is_multiple_of(8)
        && header.tests.is_multiple_of(8)
        && header.lines.is_multiple_of(8)
        && header.fixups.is_multiple_of(8);
    let ordered = header.table >= header.data
        && table_end <= header.statics
        && statics_end <= header.tests
        && tests_end <= header.lines
        && lines_end <= header.fixups;
    let entries = header.is_profiled <= 1
        && header.start != 0
        && in_code(header.start, header.code, code_end)
        && (header.main == 0 || in_code(header.main, header.code, code_end))
        && (header.panicked == 0 || in_code(header.panicked, header.code, code_end));
    (table_size && aligned && ordered && entries)
        .then_some(())
        .ok_or(Problem::NoImage)
}

/// Checks that a place is a word of a static object or of the table of tests.
fn check_fixup_place(header: &Header, place: u64) -> Result<(), Problem> {
    let aligned = place.is_multiple_of(8) && i32::try_from(place).is_ok();
    let statics_end = header.statics.checked_add(header.statics_size);
    let in_statics = statics_end.is_some_and(|end| {
        place >= header.statics && place.checked_add(8).is_some_and(|word_end| word_end <= end)
    });
    let tests_end = header
        .test_count
        .checked_mul(24)
        .and_then(|bytes| header.tests.checked_add(bytes));
    let in_tests = tests_end.is_some_and(|end| {
        place >= header.tests && place.checked_add(8).is_some_and(|word_end| word_end <= end)
    });
    (aligned && (in_statics || in_tests))
        .then_some(())
        .ok_or(Problem::NoImage)
}

/// Whether `place` is in the code that ends at `end`.
fn in_code(place: u64, code: u64, end: u64) -> bool {
    place >= code && place < end
}

/// The end of `length` bytes from `start`, which has to be at most `limit`.
fn checked_range(start: u64, length: u64, limit: u64) -> Result<u64, Problem> {
    let end = start.checked_add(length).ok_or(Problem::NoImage)?;
    (end <= limit).then_some(end).ok_or(Problem::NoImage)
}

/// A number as `u64`, if it fits.
fn as_u64(number: usize) -> Result<u64, Problem> {
    u64::try_from(number).map_err(|_| Problem::NoImage)
}

/// Where the image is, if the system mapped it with this program: in an executable for a debugger,
/// the page of its header has the list of the segments as well (PRG-76).
fn mapped(page: u64) -> Option<u64> {
    // SAFETY: `getauxval` only reads what the system gave the process.
    let segments = unsafe { libc::getauxval(libc::AT_PHDR) };
    // Elsewhere, the list comes right after the header of the file.
    let base = segments.checked_sub(u64::try_from(HEADER_SIZE).ok()?)?;
    base.is_multiple_of(page).then_some(base)
}

/// Maps the pages of a file from `from` on, which belong to code, in place of `length` bytes at `start`. They are never
/// both writable and executable, also not one after the other: systemd (`MemoryDenyWriteExecute`), and other
/// guards refuse to make code of memory that could be written.
///
/// # Safety
/// `length` bytes from `start` on, which is the start of a page, have to belong to the caller, and nobody may use them
/// meanwhile.
unsafe fn map_as_code(
    file: &File,
    from: u64,
    start: *mut libc::c_void,
    length: usize,
) -> Result<(), Problem> {
    let page = page_size()?;
    let bytes = u64::try_from(length).map_err(|_| Problem::NoImage)?;
    let address = u64::try_from(start.addr()).map_err(|_| Problem::NoImage)?;
    let aligned = bytes != 0
        && bytes.is_multiple_of(page)
        && from.is_multiple_of(page)
        && address.is_multiple_of(page);
    aligned.then_some(()).ok_or(Problem::NoImage)?;
    let from = libc::off_t::try_from(from).map_err(|_| Problem::NoImage)?;
    let protection = libc::PROT_READ | libc::PROT_EXEC;
    let flags = libc::MAP_PRIVATE | libc::MAP_FIXED;
    // SAFETY: the caller owns the pages that this one takes the place of, and the file is open.
    let code = unsafe { libc::mmap(start, length, protection, flags, file.as_raw_fd(), from) };
    if code == libc::MAP_FAILED {
        return Err(Problem::Map(io::Error::last_os_error()));
    }
    Ok(())
}

/// Maps the image into memory, where the program may change it.
fn map(file: &File, trailer: &Trailer) -> Result<u64, Problem> {
    let size = usize::try_from(trailer.size).map_err(|_| Problem::NoImage)?;
    let offset = libc::off_t::try_from(trailer.image).map_err(|_| Problem::NoImage)?;
    let protection = libc::PROT_READ | libc::PROT_WRITE;
    let descriptor = file.as_raw_fd();
    // SAFETY: a private mapping of an open file at a page; the kernel picks the address.
    let base = unsafe {
        libc::mmap(
            ptr::null_mut(),
            size,
            protection,
            libc::MAP_PRIVATE,
            descriptor,
            offset,
        )
    };
    if base == libc::MAP_FAILED {
        return Err(Problem::Map(io::Error::last_os_error()));
    }
    Ok(memory::address(base))
}

impl Image {
    /// Fills in the table of functions and the fixups.
    fn link(&self) -> Result<(), Problem> {
        let table = ptr::from_ref(&TABLE).cast::<u8>();
        let size = size_of::<Table>();
        // SAFETY: `Table` is `repr(C)` and holds only function pointers, so its bytes can be
        // read; the header check found room for it at the place of the table.
        let bytes = unsafe { slice::from_raw_parts(table, size) };
        memory::copy(self.base, offset(self.header.table)?, bytes);
        for fixup in 0..self.header.fixup_count {
            let skip = fixup.checked_mul(8).ok_or(Problem::NoImage)?;
            let entry = self
                .header
                .fixups
                .checked_add(skip)
                .ok_or(Problem::NoImage)?;
            let place = memory::read(self.base, offset(entry)?);
            check_fixup_place(&self.header, place)?;
            let at = offset(place)?;
            let word = memory::read(self.base, at);
            let target = word != 0 && word.is_multiple_of(8) && word < self.size;
            target.then_some(()).ok_or(Problem::NoImage)?;
            memory::write(self.base, at, word.wrapping_add(self.base));
        }
        Ok(())
    }

    /// Checks that every test names a text in the static objects and a function in the code.
    fn check_tests(&self) -> Result<(), Problem> {
        for test in 0..self.header.test_count {
            let skip = test.checked_mul(24).ok_or(Problem::NoImage)?;
            let entry = self
                .header
                .tests
                .checked_add(skip)
                .ok_or(Problem::NoImage)?;
            let module = self.word(entry)?;
            let name = self.word(entry.checked_add(8).ok_or(Problem::NoImage)?)?;
            let function = self.word(entry.checked_add(16).ok_or(Problem::NoImage)?)?;
            self.check_static_pointer(module)?;
            self.check_static_pointer(name)?;
            let place = function.checked_sub(self.base).ok_or(Problem::NoImage)?;
            let code_end = self
                .header
                .code
                .checked_add(self.header.code_size)
                .ok_or(Problem::NoImage)?;
            in_code(place, self.header.code, code_end)
                .then_some(())
                .ok_or(Problem::NoImage)?;
        }
        Ok(())
    }

    /// Checks that `word` points to a static object in the image.
    fn check_static_pointer(&self, word: u64) -> Result<(), Problem> {
        let place = word.checked_sub(self.base).ok_or(Problem::NoImage)?;
        let end = self
            .header
            .statics
            .checked_add(self.header.statics_size)
            .ok_or(Problem::NoImage)?;
        let fits = place >= self.header.statics
            && place.is_multiple_of(8)
            && place
                .checked_add(24)
                .is_some_and(|text_end| text_end <= end);
        fits.then_some(()).ok_or(Problem::NoImage)
    }

    /// Where the code is, and how long. The data starts at the page after it.
    fn code(&self) -> Result<(*mut libc::c_void, usize), Problem> {
        let start = memory::pointer::<libc::c_void>(self.base + self.header.code);
        let length = self.header.data.checked_sub(self.header.code);
        let length = length.and_then(|length| usize::try_from(length).ok());
        Ok((start, length.ok_or(Problem::NoImage)?))
    }

    /// Maps the code once more, so that the processor can run it. `link` changes nothing in it.
    fn map_code(&self, file: &File, trailer: &Trailer) -> Result<(), Problem> {
        let (start, length) = self.code()?;
        let from = trailer
            .image
            .checked_add(self.header.code)
            .ok_or(Problem::NoImage)?;
        // SAFETY: the code has pages of its own in the mapping of the image, which nobody uses yet.
        unsafe { map_as_code(file, from, start, length) }
    }

    /// Lets the processor run the code of an image that the system mapped, and nobody change it.
    fn protect(&self) -> Result<(), Problem> {
        let (start, length) = self.code()?;
        // SAFETY: the code starts at a page of the mapping and its pages belong to it.
        let result = unsafe { libc::mprotect(start, length, libc::PROT_READ | libc::PROT_EXEC) };
        if result != 0 {
            return Err(Problem::Map(io::Error::last_os_error()));
        }
        Ok(())
    }

    /// Hands the table of the lines to the parts that write panics and make profiles, and notes
    /// where the code is. The image stays in memory until the process ends.
    pub(crate) fn install_lines(&self) -> Result<(), Problem> {
        let start = self.address(self.header.code);
        let end = start
            .checked_add(self.header.code_size)
            .ok_or(Problem::NoImage)?;
        interrupted::set_code(start, end);
        let size = usize::try_from(self.header.lines_size).map_err(|_| Problem::NoImage)?;
        let table = memory::bytes(self.base, offset(self.header.lines)?, size);
        trace::install(table, self.base);
        if self.header.is_profiled != 0 {
            inspect::install(table, self.base);
        }
        Ok(())
    }

    /// In a program that is built for a debugger, tells the part that writes panics what to call
    /// after that. Gives back whether the program is.
    pub(crate) fn install_debugger(&self) -> bool {
        if self.header.panicked == 0 {
            return false;
        }
        failure::stop_with(self.address(self.header.panicked));
        true
    }

    /// The word at `place` in the image, after the fixups.
    pub(crate) fn word(&self, place: u64) -> Result<u64, Problem> {
        Ok(memory::read(self.base, offset(place)?))
    }

    /// Runs the function at the address `function`, which compiled code made for the runtime
    /// library to call, and gives back its value and stop signal.
    pub(crate) fn call(function: u64) -> Pair {
        let pointer = memory::pointer::<u8>(function).cast_const();
        // SAFETY: the image puts the addresses of functions without parameters, with the C calling
        // convention, at the places that the runtime library calls; the code is mapped as code.
        let function: extern "C" fn() -> Pair = unsafe { mem::transmute(pointer) };
        entries::keeping(|| function())
    }

    /// The address of a place in the image.
    pub(crate) fn address(&self, place: u64) -> u64 {
        self.base + place
    }
}

/// A place in the image as an offset for `memory`.
fn offset(place: u64) -> Result<i32, Problem> {
    i32::try_from(place).map_err(|_| Problem::NoImage)
}

#[cfg(test)]
mod tests {
    #[cfg(target_arch = "x86_64")]
    use std::env;
    #[cfg(target_arch = "x86_64")]
    use std::fs;
    #[cfg(target_arch = "x86_64")]
    use std::fs::File;
    #[cfg(target_arch = "x86_64")]
    use std::mem;
    #[cfg(target_arch = "x86_64")]
    use std::process;
    #[cfg(target_arch = "x86_64")]
    use std::ptr;

    #[cfg(target_arch = "x86_64")]
    use asterion_abi::Trailer;
    use asterion_abi::{Header, RuntimeFunction};
    #[cfg(target_arch = "x86_64")]
    use asterion_runtime_objects::memory;

    use super::{Problem, check_fixup_place, check_header, check_trailer, offset};
    #[cfg(target_arch = "x86_64")]
    use super::{map, map_as_code};

    #[cfg(target_arch = "x86_64")]
    // [ARC-18]
    #[test]
    fn code_can_be_loaded_where_no_writable_memory_may_become_code() {
        // One page of data, and one with `mov eax, 42` and `ret`.
        let mut bytes = vec![0; 8192];
        bytes[4096..4102].copy_from_slice(&[0xb8, 42, 0, 0, 0, 0xc3]);
        let path = env::temp_dir().join(format!("asterion-load-{}", process::id()));
        fs::write(&path, &bytes).unwrap();
        let file = File::open(&path).unwrap();
        fs::remove_file(&path).unwrap();
        // SAFETY: it only takes a right away from this process. Linux before 6.3 does not know it.
        unsafe { libc::prctl(libc::PR_SET_MDWE, 1, 0, 0, 0) };

        let trailer = Trailer {
            image: 0,
            size: 8192,
            fingerprint: 0,
        };
        let base = map(&file, &trailer).unwrap();
        memory::write(base, 0, 7);
        let start = memory::pointer::<libc::c_void>(base + 4096);
        // SAFETY: the second page of the mapping above.
        unsafe { map_as_code(&file, 4096, start, 4096) }.unwrap();
        // SAFETY: the page has the code of a function without parameters.
        let code: extern "C" fn() -> i32 = unsafe { mem::transmute(start) };
        assert_eq!(code(), 42);
        assert_eq!(memory::read(base, 0), 7);
    }

    // [ARC-18]
    #[test]
    fn code_is_only_mapped_at_a_page_and_a_whole_number_of_pages() {
        let file = File::open("/proc/self/exe").unwrap();
        let refused = |from: u64, start: *mut libc::c_void, length: usize| {
            // SAFETY: the unaligned range is refused before this touches any memory.
            unsafe { map_as_code(&file, from, start, length) }.is_err()
        };
        assert!(refused(1, ptr::null_mut(), 4096));
        assert!(refused(4096, ptr::null_mut(), 4095));
    }

    /// The size of a page of a machine for an image.
    const PAGE: u64 = 4096;
    /// The length of the image that `valid_header` describes, rounded to a page.
    const SIZE: u64 = 12288;

    /// A header whose parts all fit and follow each other.
    fn valid_header() -> Header {
        let table = 2 * PAGE;
        let table_size = u64::try_from(RuntimeFunction::ALL.len()).unwrap();
        let statics = table + table_size * 8;
        let statics_size = 24;
        let tests = statics + statics_size;
        let lines = tests + 24;
        let lines_size = 16;
        let fixups = lines + lines_size;
        Header {
            code: PAGE,
            code_size: 64,
            data: table,
            data_size: fixups + 8 - table,
            table,
            table_size,
            fixups,
            fixup_count: 1,
            start: PAGE,
            main: 0,
            tests,
            test_count: 1,
            statics,
            statics_size,
            lines,
            lines_size,
            is_profiled: 0,
            panicked: 0,
        }
    }

    /// Checks that changing a header makes `check_header` refuse it.
    fn refuses(change: impl FnOnce(&mut Header)) {
        let mut header = valid_header();
        change(&mut header);
        assert!(check_header(&header, SIZE, PAGE).is_err(), "{header:?}");
    }

    // [ARC-18]
    #[test]
    fn a_trailer_must_be_aligned_and_fit_the_file_before_it() {
        let trailer = Trailer {
            image: 2 * PAGE,
            size: SIZE,
            fingerprint: 0,
        };
        let length = trailer.image + trailer.size + 32;
        assert!(check_trailer(&trailer, length, PAGE).is_ok());
        // A program for a debugger has sections of its own between the image and the trailer.
        assert!(check_trailer(&trailer, length + 8, PAGE).is_ok());
        assert!(check_trailer(&trailer, length - 1, PAGE).is_err());
        assert!(check_trailer(&trailer, 16, PAGE).is_err());
        for image in [trailer.image + 1, trailer.image + PAGE / 2] {
            let bad = Trailer { image, ..trailer };
            assert!(check_trailer(&bad, length, PAGE).is_err());
        }
        let bad = Trailer {
            size: SIZE - 1,
            ..trailer
        };
        assert!(check_trailer(&bad, image_length(bad), PAGE).is_err());
        let bad = Trailer { size: 0, ..trailer };
        assert!(check_trailer(&bad, image_length(bad), PAGE).is_err());
    }

    /// The length of a file whose image is `trailer`.
    fn image_length(trailer: Trailer) -> u64 {
        trailer.image + trailer.size + 32
    }

    // [ARC-18]
    #[test]
    fn a_header_must_keep_every_part_in_the_image() {
        let header = valid_header();
        assert!(check_header(&header, SIZE, PAGE).is_ok());
        refuses(|header| header.code -= 1);
        refuses(|header| header.data -= 1);
        refuses(|header| header.code_size = header.data);
        refuses(|header| header.data_size = SIZE);
        refuses(|header| header.table_size -= 1);
        refuses(|header| header.table = header.data - 8);
        refuses(|header| header.fixup_count = u64::MAX / 8);
        refuses(|header| header.test_count = u64::MAX / 24);
        refuses(|header| header.lines_size = u64::MAX);
        refuses(|header| header.statics_size = 1);
        refuses(|header| header.is_profiled = 2);
        refuses(|header| header.start = 0);
        refuses(|header| header.start = header.code + header.code_size);
        refuses(|header| header.main = header.code - 8);
        refuses(|header| header.panicked = header.data);
        refuses(|header| header.data = u64::from(u32::MAX));
    }

    // [ARC-18]
    #[test]
    fn a_fixup_must_target_a_word_of_a_static_object_or_a_test() {
        let header = valid_header();
        for place in [
            header.statics,
            header.statics + 8,
            header.tests,
            header.tests + 16,
        ] {
            assert!(check_fixup_place(&header, place).is_ok(), "{place}");
        }
        for place in [
            header.table,
            header.lines,
            header.statics + 1,
            header.tests + 24,
            header.statics - 8,
            u64::from(u32::MAX) + 1,
        ] {
            assert!(check_fixup_place(&header, place).is_err(), "{place}");
        }
    }

    // [ARC-18]
    #[test]
    fn an_offset_that_does_not_fit_is_refused_instead_of_saturated() {
        assert!(matches!(offset(7), Ok(7)));
        assert!(matches!(offset(u64::from(u32::MAX)), Err(Problem::NoImage)));
        assert!(matches!(offset(u64::MAX), Err(Problem::NoImage)));
    }
}
