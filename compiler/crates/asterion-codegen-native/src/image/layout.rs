//! Lays out the image: the header, the code, and the data with the table of the runtime library,
//! the values outside of functions, the static objects, the tests, and the fixups (see
//! `asterion-abi`, `image.rs`).

use std::mem;

use asterion_abi::{
    FINGERPRINT, HEADER_SIZE, Header, Machine, RuntimeFunction, TRAILER_SIZE, Trailer,
};
use asterion_mir::{Program, Static};

use super::lines;
use super::machine::{Compiled, FUNCTION_ALIGNMENT, Reference};
use super::references::{self, Resolved};
use super::statics::{self, Word};
use crate::problem::{self, Made, Problem};
use crate::symbols::Symbol;

/// Where everything is in the image.
pub(super) struct Layout {
    /// The size of a page, which the header takes, and which the code and the data start at.
    page: u64,
    /// Where each function starts.
    functions: Vec<u64>,
    code_size: u64,
    data: u64,
    table: u64,
    globals: u64,
    /// Where each static object starts.
    statics: Vec<u64>,
    statics_start: u64,
    tests: u64,
    /// The table of the lines, and where it is.
    lines: (Vec<u8>, u64),
    end: u64,
}

impl Layout {
    pub(super) fn new(program: &Program, compiled: &[Compiled], machine: Machine) -> Made<Layout> {
        let page = machine.page();
        let mut at = page;
        let mut functions = Vec::new();
        for function in compiled {
            at = at.next_multiple_of(FUNCTION_ALIGNMENT);
            functions.push(at);
            at += u64::try_from(function.bytes.len()).map_err(problem::too_large)?;
        }
        let code_size = at - page;
        let data = at.next_multiple_of(page);
        let table = data;
        let globals = table + 8 * count(RuntimeFunction::ALL.len())?;
        let statics_start = globals + 8 * u64::from(program.globals);
        let mut at = statics_start;
        let mut statics = Vec::new();
        for object in &program.statics {
            statics.push(at + statics::prefix(object));
            at += static_size(object)?;
        }
        let tests = at;
        let lines = tests + 24 * count(program.tests.len())?;
        let table_of_lines = lines::table(program, compiled, &functions, page + code_size)?;
        let end = lines + count(table_of_lines.len())?;
        Ok(Layout {
            page,
            functions,
            code_size,
            data,
            table,
            globals,
            statics,
            statics_start,
            tests,
            lines: (table_of_lines, lines),
            end,
        })
    }

    /// Where each function starts in the image.
    pub(super) fn functions(&self) -> &[u64] {
        &self.functions
    }

    /// The place of a symbol in the image.
    fn place(&self, symbol: Symbol) -> Made<u64> {
        let found = match symbol {
            Symbol::Function(id) => self.functions.get(index(id.0)?).copied(),
            Symbol::Static(id) => self.statics.get(index(id.0)?).copied(),
            Symbol::Table => Some(self.table),
            Symbol::Globals => Some(self.globals),
        };
        found.ok_or(Problem::Broken("a symbol without a place"))
    }

    pub(super) fn write(&self, program: &Program, compiled: &[Compiled]) -> Made<Vec<u8>> {
        let mut image = Image {
            bytes: vec![0; usize::try_from(self.end).map_err(problem::too_large)?],
            fixups: Vec::new(),
        };
        for (function, start) in compiled.iter().zip(&self.functions) {
            image.put(*start, &function.bytes)?;
            for reference in &function.references {
                self.resolve(&mut image, *start, reference)?;
            }
        }
        for (object, start) in program.statics.iter().zip(&self.statics) {
            self.write_static(&mut image, *start, object)?;
        }
        for (position, test) in program.tests.iter().enumerate() {
            let entry = self.tests + 24 * count(position)?;
            image.address(entry, self.place(Symbol::Static(test.module))?)?;
            image.address(entry + 8, self.place(Symbol::Static(test.name))?)?;
            image.address(entry + 16, self.place(Symbol::Function(test.function))?)?;
        }
        let (table, start) = &self.lines;
        image.put(*start, table)?;
        self.finish(program, image)
    }

    fn resolve(&self, image: &mut Image, start: u64, reference: &Reference) -> Made<()> {
        let at = start + reference.offset;
        let target = self.place(reference.symbol)?.cast_signed() + reference.addend;
        match references::resolve(reference.kind, at.cast_signed(), target)? {
            Resolved::Distance(distance) => image.put(at, &distance.to_le_bytes()),
            Resolved::Address => image.address(at, target.cast_unsigned()),
            Resolved::Bits(bits) => image.add_bits(at, bits),
        }
    }

    fn write_static(&self, image: &mut Image, place: u64, object: &Static) -> Made<()> {
        let start = place.wrapping_sub(statics::prefix(object));
        let words = statics::words(object, |symbol| self.place(symbol))?;
        for (position, word) in words.into_iter().enumerate() {
            let at = start + 8 * count(position)?;
            match word {
                Word::Plain(bytes) => image.put(at, &bytes)?,
                Word::Address(place) => image.address(at, place)?,
                Word::Here(offset) => image.address(at, start + offset)?,
            }
        }
        Ok(())
    }

    fn finish(&self, program: &Program, mut image: Image) -> Made<Vec<u8>> {
        let fixups = image.bytes.len().next_multiple_of(8);
        image.bytes.resize(fixups, 0);
        let fixup_count = count(image.fixups.len())?;
        for fixup in mem::take(&mut image.fixups) {
            image.bytes.extend_from_slice(&fixup.to_le_bytes());
        }
        let entry = |function: Option<asterion_mir::FunctionId>| -> Made<u64> {
            function.map_or(Ok(0), |function| self.place(Symbol::Function(function)))
        };
        let header = Header {
            code: self.page,
            code_size: self.code_size,
            data: self.data,
            data_size: count(image.bytes.len())? - self.data,
            table: self.table,
            table_size: count(RuntimeFunction::ALL.len())?,
            fixups: count(fixups)?,
            fixup_count,
            start: entry(program.start)?,
            main: entry(program.main)?,
            tests: self.tests,
            test_count: count(program.tests.len())?,
            statics: self.statics_start,
            statics_size: self.tests - self.statics_start,
            lines: self.lines.1,
            lines_size: count(self.lines.0.len())?,
            is_profiled: u64::from(program.is_profiled()),
            panicked: entry(program.names.as_ref().and_then(|names| names.panicked))?,
        };
        image.put(0, &header.bytes())?;
        let size = image
            .bytes
            .len()
            .next_multiple_of(usize::try_from(self.page).map_err(problem::too_large)?);
        image.bytes.resize(size, 0);
        Ok(image.bytes)
    }
}

/// The bytes of the image while they are written, and the places that hold addresses.
struct Image {
    bytes: Vec<u8>,
    fixups: Vec<u64>,
}

impl Image {
    fn put(&mut self, at: u64, bytes: &[u8]) -> Made<()> {
        let at = usize::try_from(at).map_err(problem::too_large)?;
        let place = self.bytes.get_mut(at..at + bytes.len());
        place
            .ok_or(Problem::Broken("a place outside the image"))?
            .copy_from_slice(bytes);
        Ok(())
    }

    /// Sets bits of the instruction at a place, which are zero in it.
    fn add_bits(&mut self, at: u64, bits: u32) -> Made<()> {
        let at = usize::try_from(at).map_err(problem::too_large)?;
        let place = self.bytes.get_mut(at..at + 4);
        let place = place.ok_or(Problem::Broken("a place outside the image"))?;
        for (byte, set) in place.iter_mut().zip(bits.to_le_bytes()) {
            *byte |= set;
        }
        Ok(())
    }

    /// Writes a place in the image, to which the loader adds the address of the image.
    fn address(&mut self, at: u64, place: u64) -> Made<()> {
        self.fixups.push(at);
        self.put(at, &place.to_le_bytes())
    }
}

fn static_size(object: &Static) -> Made<u64> {
    let words = statics::words(object, |_| Ok(0))?;
    Ok(8 * count(words.len())?)
}

fn count(number: usize) -> Made<u64> {
    u64::try_from(number).map_err(problem::too_large)
}

fn index(number: u32) -> Made<usize> {
    usize::try_from(number).map_err(problem::too_large)
}

/// The executable for a machine: the start program, the image at the next page, and the trailer.
#[must_use]
pub fn executable(start: &[u8], image: &[u8], machine: Machine) -> Vec<u8> {
    let page = usize::try_from(machine.page()).unwrap_or(4096);
    let place = start.len().next_multiple_of(page);
    let trailer = trailer(u64::try_from(place).unwrap_or_default(), image);
    let capacity = place
        .saturating_add(image.len())
        .saturating_add(trailer.len());
    let mut bytes = Vec::with_capacity(capacity);
    bytes.extend_from_slice(start);
    bytes.resize(place, 0);
    bytes.extend_from_slice(image);
    bytes.extend_from_slice(&trailer);
    debug_assert_eq!(trailer.len(), TRAILER_SIZE);
    debug_assert!(HEADER_SIZE <= page);
    bytes
}

/// The end of an executable whose image is at a place in the file.
pub(super) fn trailer(place: u64, image: &[u8]) -> Vec<u8> {
    let trailer = Trailer {
        image: place,
        size: u64::try_from(image.len()).unwrap_or_default(),
        fingerprint: FINGERPRINT,
    };
    trailer.bytes()
}

#[cfg(test)]
mod tests {
    use asterion_abi::{Machine, TRAILER_SIZE};

    use super::executable;

    // [ARC-18]
    #[test]
    fn the_executable_joins_the_start_program_and_the_image_at_a_page() {
        let start = b"start";
        let image = [7_u8; 16];
        let machine = Machine::X64;
        let page = usize::try_from(machine.page()).unwrap();
        let bytes = executable(start, &image, machine);
        assert!(bytes.starts_with(start));
        assert_eq!(bytes.get(page..page + image.len()), Some(&image[..]));
        assert_eq!(bytes.len(), page + image.len() + TRAILER_SIZE);
    }
}
