//! How the entries of DWARF are written (`.debug_abbrev`): for each kind, what it has.

use super::bytes::Bytes;

/// The kinds of entries. Their numbers are their positions here, counted from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry {
    Program,
    Function,
    /// A function that gives back a value which a debugger can show.
    FunctionWithResult,
    /// A function of the standard library.
    Library,
    Parameter,
    Variable,
    Scope,
    Base,
    Name,
    Pointer,
    Structure,
    Empty,
    Union,
    Member,
    Array,
    Range,
}

/// An attribute and its form (`DW_AT_...` and `DW_FORM_...`).
#[derive(Debug, Clone, Copy)]
struct Attribute {
    name: u8,
    form: u8,
}

const fn attribute(name: u8, form: u8) -> Attribute {
    Attribute { name, form }
}

/// The forms.
mod form {
    pub(super) const ADDRESS: u8 = 1;
    pub(super) const HALF: u8 = 5;
    pub(super) const WORD: u8 = 6;
    pub(super) const LONG: u8 = 7;
    pub(super) const TEXT: u8 = 8;
    pub(super) const BYTE: u8 = 0x0b;
    pub(super) const NUMBER: u8 = 0x0f;
    pub(super) const ENTRY: u8 = 0x13;
    pub(super) const SECTION: u8 = 0x17;
    pub(super) const EXPRESSION: u8 = 0x18;
    pub(super) const YES: u8 = 0x19;
}

const NAME: Attribute = attribute(3, form::TEXT);
const TYPE: Attribute = attribute(0x49, form::ENTRY);
const START: Attribute = attribute(0x11, form::ADDRESS);
const PLACE: Attribute = attribute(2, form::EXPRESSION);
const SIZE: Attribute = attribute(0x0b, form::NUMBER);

/// Whether other entries are inside of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    Others,
    Nothing,
}

/// What an entry looks like: its tag (`DW_TAG_...`), whether others are inside of it, and its
/// attributes.
struct Look {
    entry: Entry,
    tag: u8,
    holds: Holds,
    attributes: &'static [Attribute],
}

const fn look(entry: Entry, tag: u8, holds: Holds, attributes: &'static [Attribute]) -> Look {
    Look {
        entry,
        tag,
        holds,
        attributes,
    }
}

/// The end, in 4 bytes from the start, the frame, and that every file can name the function.
const FUNCTION: [Attribute; 3] = [
    attribute(0x12, form::WORD),
    attribute(0x40, form::EXPRESSION),
    attribute(0x3f, form::YES),
];
/// The file and the line.
const WHERE: [Attribute; 2] = [attribute(0x3a, form::NUMBER), attribute(0x3b, form::NUMBER)];

/// All of them, in the order of [`Entry`].
const LOOKS: [Look; 16] = [
    look(
        Entry::Program,
        0x11,
        Holds::Others,
        &[
            attribute(0x25, form::TEXT),
            attribute(0x13, form::HALF),
            NAME,
            attribute(0x1b, form::TEXT),
            START,
            attribute(0x12, form::LONG),
            attribute(0x10, form::SECTION),
        ],
    ),
    look(
        Entry::Function,
        0x2e,
        Holds::Others,
        &[
            NAME,
            START,
            FUNCTION[0],
            FUNCTION[1],
            FUNCTION[2],
            WHERE[0],
            WHERE[1],
        ],
    ),
    look(
        Entry::FunctionWithResult,
        0x2e,
        Holds::Others,
        &[
            NAME,
            START,
            FUNCTION[0],
            FUNCTION[1],
            FUNCTION[2],
            WHERE[0],
            WHERE[1],
            TYPE,
        ],
    ),
    look(
        Entry::Library,
        0x2e,
        Holds::Nothing,
        &[NAME, START, FUNCTION[0], FUNCTION[1], FUNCTION[2]],
    ),
    look(Entry::Parameter, 5, Holds::Nothing, &[NAME, TYPE, PLACE]),
    look(Entry::Variable, 0x34, Holds::Nothing, &[NAME, TYPE, PLACE]),
    look(
        Entry::Scope,
        0x0b,
        Holds::Others,
        &[attribute(0x55, form::SECTION)],
    ),
    look(
        Entry::Base,
        0x24,
        Holds::Nothing,
        &[NAME, attribute(0x3e, form::BYTE), SIZE],
    ),
    look(Entry::Name, 0x16, Holds::Nothing, &[NAME, TYPE]),
    look(Entry::Pointer, 0x0f, Holds::Nothing, &[TYPE, SIZE]),
    look(Entry::Structure, 0x13, Holds::Others, &[NAME, SIZE]),
    look(Entry::Empty, 0x13, Holds::Nothing, &[NAME, SIZE]),
    look(Entry::Union, 0x17, Holds::Others, &[NAME, SIZE]),
    look(
        Entry::Member,
        0x0d,
        Holds::Nothing,
        &[NAME, TYPE, attribute(0x38, form::NUMBER)],
    ),
    look(Entry::Array, 1, Holds::Others, &[TYPE]),
    look(Entry::Range, 0x21, Holds::Nothing, &[TYPE]),
];

impl Entry {
    /// The number of the kind, by which an entry starts.
    pub(super) fn number(self) -> u64 {
        let before = LOOKS.iter().take_while(|look| look.entry != self);
        before.fold(1, |number, _| number + 1)
    }
}

/// The section that says how entries are written.
pub(super) fn looks() -> Bytes {
    let mut section = Bytes::default();
    for (number, look) in (1..).zip(&LOOKS) {
        section.number(number);
        section.number(u64::from(look.tag));
        section.byte(match look.holds {
            Holds::Others => 1,
            Holds::Nothing => 0,
        });
        for attribute in look.attributes {
            section.number(u64::from(attribute.name));
            section.number(u64::from(attribute.form));
        }
        section.0.extend_from_slice(&[0, 0]);
    }
    section.byte(0);
    section
}
