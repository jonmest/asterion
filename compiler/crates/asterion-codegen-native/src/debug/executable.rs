//! An executable in which the system and a debugger find the program (PRG-76). It is the start
//! program and the image, as every executable, but it also says in the way of ELF where the code
//! and the data of the image are. So the system maps them when the program starts, always at the
//! same distance from the start program, and the sections with DWARF name their addresses. The
//! start program sees that its image is there, and does not map it.
//!
//! The image is as far from the start of the file as from the start of the memory of the program,
//! which older versions of Linux need to find the list of the segments.

use std::borrow::Cow;

use asterion_abi::{HEADER_SIZE, Header, Machine};

use super::bytes::Bytes;
use crate::problem::{self, Made, Problem};

/// The sizes of the parts of an ELF file.
const FILE_HEADER: usize = 64;
const SEGMENT: usize = 56;
const SECTION: usize = 64;

/// Where the numbers of the header are that change, and their sizes in the file: the lists of
/// the segments and of the sections, how many each has, and the section with their names.
const SEGMENTS_AT: usize = 32;
const SECTIONS_AT: usize = 40;
const SEGMENT_COUNT: usize = 56;
const SECTION_COUNT: usize = 60;
const NAMES: usize = 62;
/// The section with what the program calls of the runtime library
/// (`asterion-runtime-objects/src/entries.rs`), and what a debugger calls it.
const ENTRIES_OF: &[u8] = b"asterion_entries\0";
pub(super) const ENTRIES: &str = "entries";

/// What a segment is for (`PF_...`), and the kind of those that are mapped (`PT_LOAD`).
const RUN: u32 = 1;
const WRITE: u32 = 2;
const READ: u32 = 4;
const MAPPED: u32 = 1;

const NO_ADDRESS: u64 = 0;

/// A start program that is read.
pub(crate) struct Start<'bytes> {
    bytes: &'bytes [u8],
    /// What is added to a place in the file to get its address.
    distance: u64,
    /// The first address after it, from the start of the file.
    end: u64,
}

/// Where something is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Spot {
    /// In the file.
    pub(crate) place: u64,
    /// In the memory, as the file gives it.
    pub(crate) address: u64,
}

const NOT_ELF: Problem = Problem::Broken("a start program that is not an ELF file");

impl<'bytes> Start<'bytes> {
    pub(crate) fn read(bytes: &'bytes [u8]) -> Made<Self> {
        let mut found = Start {
            bytes,
            distance: 0,
            end: u64::try_from(bytes.len()).map_err(problem::too_large)?,
        };
        let mut is_first = true;
        for segment in found.segments()? {
            if number(segment, 0, 4)? != u64::from(MAPPED) {
                continue;
            }
            let (place, address) = (number(segment, 8, 8)?, number(segment, 16, 8)?);
            if is_first {
                found.distance = address.checked_sub(place).ok_or(NOT_ELF)?;
                is_first = false;
            }
            let end = address + number(segment, 40, 8)?;
            found.end = found.end.max(end.saturating_sub(found.distance));
        }
        Ok(found)
    }

    /// Where the image goes.
    pub(crate) fn image(&self, machine: Machine) -> Spot {
        let place = self.end.next_multiple_of(machine.page());
        Spot {
            place,
            address: place + self.distance,
        }
    }

    /// Each section with code as one function, because its own functions have no names.
    pub(super) fn code(&self) -> Made<Vec<Symbol<'static>>> {
        let sections = self.sections()?;
        let names = usize::try_from(number(self.bytes, NAMES, 2)?).map_err(problem::too_large)?;
        let texts = number(sections.get(names).ok_or(NOT_ELF)?, 24, 8)?;
        let mut code = Vec::new();
        for (position, found) in sections.iter().enumerate() {
            if number(found, 8, 8)? & section::RUNS == 0 {
                continue;
            }
            let at = usize::try_from(texts + number(found, 0, 4)?).map_err(problem::too_large)?;
            let is_entries =
                (self.bytes.get(at..)).is_some_and(|text| text.starts_with(ENTRIES_OF));
            code.push(Symbol {
                name: Cow::Borrowed(if is_entries { ENTRIES } else { "runtime" }),
                address: number(found, 16, 8)?,
                size: number(found, 32, 8)?,
                section: Within::Start(position),
            });
        }
        Ok(code)
    }

    fn segments(&self) -> Made<Vec<&'bytes [u8]>> {
        entries(self.bytes, SEGMENTS_AT, SEGMENT_COUNT, SEGMENT)
    }

    fn sections(&self) -> Made<Vec<&'bytes [u8]>> {
        entries(self.bytes, SECTIONS_AT, SECTION_COUNT, SECTION)
    }
}

/// The entries of a list of a file, whose place and length are at these places in its header.
fn entries(bytes: &[u8], at: usize, count: usize, size: usize) -> Made<Vec<&[u8]>> {
    let start = usize::try_from(number(bytes, at, 8)?).map_err(problem::too_large)?;
    let count = usize::try_from(number(bytes, count, 2)?).map_err(problem::too_large)?;
    let list = bytes.get(start..start + count * size).ok_or(NOT_ELF)?;
    Ok(list.chunks_exact(size).collect())
}

/// The number of `size` bytes at a place.
fn number(bytes: &[u8], at: usize, size: usize) -> Made<u64> {
    let found = bytes.get(at..at + size).ok_or(NOT_ELF)?;
    let mut word = [0; 8];
    for (to, from) in word.iter_mut().zip(found) {
        *to = *from;
    }
    Ok(u64::from_le_bytes(word))
}

/// A section that is added.
pub(super) struct Section {
    pub(super) name: &'static str,
    /// What it is (`SHT_...`), and what happens to it (`SHF_...`).
    pub(super) kind: u32,
    pub(super) flags: u64,
    pub(super) content: Content,
    /// The position of the section that it needs, and another number that its kind has.
    pub(super) link: u32,
    pub(super) info: u32,
}

/// What is in a section.
pub(super) enum Content {
    /// A part of the image, from one place to another.
    Image(u64, u64),
    /// Bytes that are only for tools.
    Bytes(Bytes),
}

/// The kinds of sections that are added, and what the code and the data of the image are.
mod section {
    pub(super) const CONTENT: u32 = 1;
    pub(super) const SYMBOLS: u32 = 2;
    pub(super) const TEXTS: u32 = 3;
    /// The flag of sections with code that runs.
    pub(super) const RUNS: u64 = 4;
    pub(super) const CODE: u64 = 2 | RUNS;
    pub(super) const DATA: u64 = 3;
}

/// A name for an address, for the lists of calls and for `perf`.
pub(super) struct Symbol<'program> {
    pub(super) name: Cow<'program, str>,
    pub(super) address: u64,
    pub(super) size: u64,
    pub(super) section: Within,
}

/// The section that a symbol is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Within {
    /// The code of the image.
    Image,
    /// The one of the start program with this position.
    Start(usize),
}

/// A part of DWARF.
pub(super) struct Description {
    /// The name of its section.
    pub(super) section: &'static str,
    pub(super) content: Bytes,
}

/// What the executable gets for tools besides the image.
pub(super) struct ForTools<'program> {
    pub(super) described: Vec<Description>,
    pub(super) symbols: Vec<Symbol<'program>>,
}

/// The start program and the image as an ELF file. What `asterion_abi` puts at its end comes after
/// it.
pub(super) fn executable(
    start: &Start<'_>,
    image: &[u8],
    tools: ForTools<'_>,
    machine: Machine,
) -> Made<Vec<u8>> {
    let Spot { place, address } = start.image(machine);
    let header = Header::read(image).ok_or(Problem::Broken("an image without a header"))?;
    let mut file = start.bytes.to_vec();
    file.resize(usize::try_from(place).map_err(problem::too_large)?, 0);
    file.extend_from_slice(image);
    let size = u64::try_from(image.len()).map_err(problem::too_large)?;
    let segments = segments(
        start,
        Spot { place, address },
        [header.code, header.data, size],
    )?;
    // The page of the header has room after it.
    let at = place + u64::try_from(HEADER_SIZE).map_err(problem::too_large)?;
    if at + u64::try_from(segments.0.len()).map_err(problem::too_large)? > place + header.code {
        return Err(Problem::Broken("a start program with many segments"));
    }
    put(&mut file, at, &segments.0)?;
    put(&mut file, 32, &at.to_le_bytes())?;
    let count = segments.0.len() / SEGMENT;
    put(&mut file, 56, &half(count)?)?;

    let first = start.sections()?.len();
    let sections = sections(tools, [header.code, header.data, size], first)?;
    write_sections(start, file, sections, Spot { place, address })
}

/// The segments of the start program, and three for the image: its header, its code, and its data.
fn segments(
    start: &Start<'_>,
    Spot { place, address }: Spot,
    [code, data, end]: [u64; 3],
) -> Made<Bytes> {
    let mut all = Bytes::default();
    for segment in start.segments()? {
        all.0.extend_from_slice(segment);
    }
    let parts = [
        (0, code, READ),
        (code, data, READ | RUN),
        (data, end, READ | WRITE),
    ];
    for (from, to, flags) in parts {
        all.word(MAPPED);
        all.word(flags);
        all.long(place + from);
        all.long(address + from);
        all.long(address + from);
        all.long(to - from);
        all.long(to - from);
        all.long(4096);
    }
    Ok(all)
}

/// The sections that are added after the `first` ones of the start program.
fn sections(tools: ForTools<'_>, [code, data, end]: [u64; 3], first: usize) -> Made<Vec<Section>> {
    let plain = |name, content| Section {
        name,
        kind: section::CONTENT,
        flags: 0,
        content,
        link: 0,
        info: 0,
    };
    let mut sections = vec![
        Section {
            flags: section::CODE,
            ..plain(".asterion.code", Content::Image(code, data))
        },
        Section {
            flags: section::DATA,
            ..plain(".asterion.data", Content::Image(data, end))
        },
    ];
    for part in tools.described {
        sections.push(plain(part.section, Content::Bytes(part.content)));
    }
    let (symbols, names) = symbols(&tools.symbols, first)?;
    let names_at = first + sections.len() + 1;
    sections.push(Section {
        kind: section::SYMBOLS,
        link: u32::try_from(names_at).map_err(problem::too_large)?,
        // How many symbols only this file knows: all of them.
        info: u32::try_from(symbols.0.len() / 24).map_err(problem::too_large)?,
        ..plain(".symtab", Content::Bytes(symbols))
    });
    sections.push(Section {
        kind: section::TEXTS,
        ..plain(".strtab", Content::Bytes(names))
    });
    Ok(sections)
}

/// The list of the symbols, and their names.
fn symbols(all: &[Symbol<'_>], code: usize) -> Made<(Bytes, Bytes)> {
    let (mut symbols, mut names) = (Bytes(vec![0; 24]), Bytes(vec![0]));
    for symbol in all {
        let section = match symbol.section {
            Within::Image => code,
            Within::Start(position) => position,
        };
        symbols.word(names.position()?);
        names.text(&symbol.name);
        // A function that only this file knows.
        symbols.byte(2);
        symbols.byte(0);
        symbols.half(u16::try_from(section).map_err(problem::too_large)?);
        symbols.long(symbol.address);
        symbols.long(symbol.size);
    }
    Ok((symbols, names))
}

/// Writes the content of the new sections, their names, and the list of all sections.
fn write_sections(
    start: &Start<'_>,
    mut file: Vec<u8>,
    sections: Vec<Section>,
    Spot { place, address }: Spot,
) -> Made<Vec<u8>> {
    let old = start.sections()?;
    let names = usize::try_from(number(start.bytes, NAMES, 2)?).map_err(problem::too_large)?;
    let mut list = Bytes::default();
    for section in &old {
        list.0.extend_from_slice(section);
    }
    let old_names = old.get(names).copied().ok_or(NOT_ELF)?;
    let from = usize::try_from(number(old_names, 24, 8)?).map_err(problem::too_large)?;
    let size = usize::try_from(number(old_names, 32, 8)?).map_err(problem::too_large)?;
    // The names of the start program stay where they are in the text, and the new ones follow.
    let mut texts = Bytes(start.bytes.get(from..from + size).ok_or(NOT_ELF)?.to_vec());
    let count = old.len() + sections.len() + 1;
    for section in sections {
        let (at, address, size) = match &section.content {
            Content::Image(from, to) => (place + from, address + from, to - from),
            Content::Bytes(bytes) => {
                let at = append(&mut file, bytes)?;
                let size = u64::try_from(bytes.0.len()).map_err(problem::too_large)?;
                (at, NO_ADDRESS, size)
            }
        };
        let name = texts.position()?;
        texts.text(section.name);
        add_section(&mut list, name, &section, [address, at, size]);
    }
    let name = texts.position()?;
    texts.text(".names");
    let at = append(&mut file, &texts)?;
    let of_names = Section {
        name: ".names",
        kind: section::TEXTS,
        flags: 0,
        content: Content::Bytes(Bytes::default()),
        link: 0,
        info: 0,
    };
    let size = u64::try_from(texts.0.len()).map_err(problem::too_large)?;
    add_section(&mut list, name, &of_names, [NO_ADDRESS, at, size]);
    let at = append(&mut file, &list)?;
    put(&mut file, 40, &at.to_le_bytes())?;
    put(&mut file, 60, &half(count)?)?;
    put(&mut file, 62, &half(count - 1)?)?;
    debug_assert!(FILE_HEADER <= file.len());
    Ok(file)
}

fn add_section(list: &mut Bytes, name: u32, section: &Section, [address, at, size]: [u64; 3]) {
    list.word(name);
    list.word(section.kind);
    list.long(section.flags);
    list.long(address);
    list.long(at);
    list.long(size);
    list.word(section.link);
    list.word(section.info);
    let (alignment, entry) = if section.kind == section::SYMBOLS {
        (8, 24)
    } else {
        (1, 0)
    };
    list.long(alignment);
    list.long(entry);
}

/// Adds bytes at the end of the file, at a multiple of 8, and gives back where they are.
fn append(file: &mut Vec<u8>, bytes: &Bytes) -> Made<u64> {
    file.resize(file.len().next_multiple_of(8), 0);
    let at = u64::try_from(file.len()).map_err(problem::too_large)?;
    file.extend_from_slice(&bytes.0);
    Ok(at)
}

fn put(file: &mut [u8], at: u64, bytes: &[u8]) -> Made<()> {
    let at = usize::try_from(at).map_err(problem::too_large)?;
    let place = file.get_mut(at..at + bytes.len());
    place.ok_or(NOT_ELF)?.copy_from_slice(bytes);
    Ok(())
}

fn half(count: usize) -> Made<[u8; 2]> {
    Ok(u16::try_from(count)
        .map_err(problem::too_large)?
        .to_le_bytes())
}
