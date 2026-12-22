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

use asterion_abi::{HEADER_SIZE, Header, StartMark, TRAILER_SIZE, Trailer};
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
    let mut bytes = [0; TRAILER_SIZE];
    let at = length
        .checked_sub(u64::try_from(TRAILER_SIZE).unwrap_or(u64::MAX))
        .ok_or(Problem::NoImage)?;
    file.read_exact_at(&mut bytes, at).map_err(Problem::Read)?;
    let trailer = Trailer::read(&bytes).ok_or(Problem::NoImage)?;
    // The compiler looks for the mark in the file, so it has to stay there.
    if trailer.fingerprint != hint::black_box(&MARK).fingerprint() {
        return Err(Problem::OtherRuntime);
    }
    let base = match mapped() {
        Some(base) => base,
        None => map(&file, &trailer)?,
    };
    let header = memory::bytes(base, 0, HEADER_SIZE);
    let header = Header::read(header).ok_or(Problem::NoImage)?;
    let image = Image { base, header };
    image.link();
    image.protect()?;
    Ok(image)
}

/// Where the image is, if the system mapped it with this program: in an executable for a debugger,
/// the page of its header has the list of the segments as well (PRG-76).
fn mapped() -> Option<u64> {
    // SAFETY: `getauxval` only reads what the system gave the process.
    let segments = unsafe { libc::getauxval(libc::AT_PHDR) };
    // Elsewhere, the list comes right after the header of the file.
    let base = segments.checked_sub(u64::try_from(HEADER_SIZE).ok()?)?;
    base.is_multiple_of(4096).then_some(base)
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
    fn link(&self) {
        let table = ptr::from_ref(&TABLE).cast::<u8>();
        let size = size_of::<Table>();
        // SAFETY: `Table` is `repr(C)` and holds only function pointers, so its bytes can be
        // read; the image has room for `size` bytes at the place of the table, as checked by the
        // fingerprint in `load`.
        let bytes = unsafe { slice::from_raw_parts(table, size) };
        memory::copy(self.base, offset(self.header.table), bytes);
        for fixup in 0..self.header.fixup_count {
            let place = memory::read(self.base, offset(self.header.fixups + fixup * 8));
            let word = memory::read(self.base, offset(place));
            memory::write(self.base, offset(place), word.wrapping_add(self.base));
        }
    }

    /// Lets the processor run the code, and nobody change it.
    fn protect(&self) -> Result<(), Problem> {
        let start = memory::pointer::<libc::c_void>(self.base + self.header.code);
        // The data starts at the page after the code.
        let length = self.header.data.checked_sub(self.header.code);
        let length = length.and_then(|length| usize::try_from(length).ok());
        let length = length.ok_or(Problem::NoImage)?;
        // SAFETY: the code starts at a page of the mapping and its pages belong to it.
        let result = unsafe { libc::mprotect(start, length, libc::PROT_READ | libc::PROT_EXEC) };
        if result != 0 {
            return Err(Problem::Map(io::Error::last_os_error()));
        }
        Ok(())
    }

    /// Hands the table of the lines to the parts that write panics and make profiles, and notes
    /// where the code is. The image stays in memory until the process ends.
    pub(crate) fn install_lines(&self) {
        let start = self.address(self.header.code);
        interrupted::set_code(start, start + self.header.code_size);
        let size = usize::try_from(self.header.lines_size).unwrap_or_default();
        let table = memory::bytes(self.base, offset(self.header.lines), size);
        trace::install(table, self.base);
        if self.header.is_profiled != 0 {
            inspect::install(table, self.base);
        }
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
    pub(crate) fn word(&self, place: u64) -> u64 {
        memory::read(self.base, offset(place))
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
fn offset(place: u64) -> i32 {
    i32::try_from(place).unwrap_or(i32::MAX)
}
