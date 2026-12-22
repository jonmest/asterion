//! The part of DWARF with the functions, their variables, and the types (`.debug_info`).

use asterion_mir::names::{Held, NamedFunction, Role, TypeId, Variable};

use super::bytes::Bytes;
use super::code::Code;
use super::looks::Entry;
use crate::problem::{self, Made, Problem};

/// Where an entry starts in the section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Place(u32);

/// Where the code of the program is.
#[derive(Debug, Clone, Copy)]
pub(super) struct Extent {
    pub(super) start: u64,
    pub(super) size: u64,
}

/// The whole program, as its entry describes it.
pub(super) struct Whole<'program> {
    pub(super) code: Extent,
    /// The path of the file with `main`, and the folder that all paths start from.
    pub(super) path: &'program str,
    pub(super) folder: &'program str,
    /// The number of the register with the address of the frame.
    pub(super) frame: u8,
    /// How many types there are.
    pub(super) types: usize,
}

/// A function, as its entry describes it.
pub(super) struct Described<'program> {
    pub(super) address: u64,
    pub(super) size: u32,
    pub(super) named: &'program NamedFunction,
    /// The number of its file.
    pub(super) file: u64,
    pub(super) code: &'program Code,
}

/// A place in the section that refers to a type.
struct Reference {
    at: u32,
    ty: TypeId,
}

/// The section with the entries while it is written, with that of the ranges of scopes.
pub(super) struct Info {
    entries: Bytes,
    ranges: Bytes,
    /// Where the length of the section is.
    length: u32,
    code: Extent,
    /// The number of the register with the address of the frame.
    frame: u8,
    /// Where the entry of each type starts.
    types: Vec<Place>,
    /// The places that refer to a type whose entry may not be there yet.
    references: Vec<Reference>,
}

impl Info {
    /// Starts with the entry of the whole program.
    pub(super) fn new(whole: &Whole<'_>) -> Made<Info> {
        let mut info = Info {
            entries: Bytes::default(),
            ranges: Bytes::default(),
            length: 0,
            code: whole.code,
            frame: whole.frame,
            types: vec![Place::default(); whole.types],
            references: Vec::new(),
        };
        info.length = info.entries.room()?;
        let entries = &mut info.entries;
        entries.half(4);
        entries.word(0);
        entries.byte(8);
        info.start(Entry::Program)?;
        let entries = &mut info.entries;
        entries.text("asterion");
        // C, whose expressions a debugger can read: `order.lines` is a field in it as well.
        entries.half(0x0c);
        entries.text(whole.path);
        entries.text(whole.folder);
        entries.long(whole.code.start);
        entries.long(whole.code.size);
        entries.word(0);
        Ok(info)
    }

    /// Starts an entry, and gives back where it is.
    fn start(&mut self, entry: Entry) -> Made<Place> {
        let at = Place(self.entries.position()?);
        self.entries.number(entry.number());
        Ok(at)
    }

    /// Ends the entries inside of the last one that has room for others.
    pub(super) fn close(&mut self) {
        self.entries.byte(0);
    }

    /// Refers to a type by its number.
    fn refer(&mut self, ty: TypeId) -> Made<()> {
        let at = self.entries.room()?;
        self.references.push(Reference { at, ty });
        Ok(())
    }

    pub(super) fn base(&mut self, name: &str, encoding: u8, size: u8) -> Made<Place> {
        let at = self.start(Entry::Base)?;
        self.entries.text(name);
        self.entries.byte(encoding);
        self.entries.number(u64::from(size));
        Ok(at)
    }

    /// A structure or union, whose members come next, up to `close`.
    pub(super) fn open(&mut self, entry: Entry, name: &str, size: u64) -> Made<Place> {
        let at = self.start(entry)?;
        self.entries.text(name);
        self.entries.number(size);
        Ok(at)
    }

    pub(super) fn empty(&mut self, name: &str, size: u64) -> Made<Place> {
        self.open(Entry::Empty, name, size)
    }

    pub(super) fn member(&mut self, name: &str, ty: Place, place: u64) -> Made<()> {
        self.start(Entry::Member)?;
        self.entries.text(name);
        self.entries.word(ty.0);
        self.entries.number(place);
        Ok(())
    }

    pub(super) fn member_of_type(&mut self, name: &str, ty: TypeId, place: u64) -> Made<()> {
        self.start(Entry::Member)?;
        self.entries.text(name);
        self.refer(ty)?;
        self.entries.number(place);
        Ok(())
    }

    pub(super) fn pointer(&mut self, to: Place) -> Made<Place> {
        let at = self.start(Entry::Pointer)?;
        self.entries.word(to.0);
        self.entries.number(8);
        Ok(at)
    }

    /// A name for the type that starts at a place.
    pub(super) fn name_of(&mut self, name: &str, ty: Place) -> Made<Place> {
        let at = self.start(Entry::Name)?;
        self.entries.text(name);
        self.entries.word(ty.0);
        Ok(at)
    }

    /// A name for another type of the program.
    pub(super) fn named(&mut self, name: &str, ty: TypeId) -> Made<Place> {
        let at = self.start(Entry::Name)?;
        self.entries.text(name);
        self.refer(ty)?;
        Ok(at)
    }

    pub(super) fn array_of(&mut self, element: Place, index: Place) -> Made<Place> {
        let at = self.start(Entry::Array)?;
        self.entries.word(element.0);
        self.finish_array(index)?;
        Ok(at)
    }

    pub(super) fn array_of_type(&mut self, element: TypeId, index: Place) -> Made<Place> {
        let at = self.start(Entry::Array)?;
        self.refer(element)?;
        self.finish_array(index)?;
        Ok(at)
    }

    /// An array does not say how many elements it has: its object does.
    fn finish_array(&mut self, index: Place) -> Made<()> {
        self.start(Entry::Range)?;
        self.entries.word(index.0);
        self.close();
        Ok(())
    }

    /// Notes where the entry of a type starts.
    pub(super) fn place_type(&mut self, TypeId(ty): TypeId, start: Place) -> Made<()> {
        let position = usize::try_from(ty).map_err(problem::too_large)?;
        let place = self.types.get_mut(position);
        *place.ok_or(Problem::Broken("a type without a number"))? = start;
        Ok(())
    }

    /// Adds code of the libraries as a function without variables.
    pub(super) fn library(&mut self, name: &str, address: u64, size: u64) -> Made<()> {
        self.start(Entry::Library)?;
        let size = u32::try_from(size).map_err(problem::too_large)?;
        self.function_head(name, address, size)
    }

    fn function_head(&mut self, name: &str, address: u64, size: u32) -> Made<()> {
        self.entries.text(name);
        self.entries.long(address);
        self.entries.word(size);
        // The frame is at the address in a register (`DW_OP_reg...`).
        let mut frame = Bytes::default();
        frame.byte(0x50 + self.frame);
        self.entries.block(&frame)
    }

    /// Adds a function of the program with its variables.
    pub(super) fn function(
        &mut self,
        function: &Described<'_>,
        result: Option<TypeId>,
    ) -> Made<()> {
        let entry = match result {
            Some(_) => Entry::FunctionWithResult,
            None => Entry::Function,
        };
        self.start(entry)?;
        let named = function.named;
        self.function_head(&named.name, function.address, function.size)?;
        self.entries.number(function.file);
        self.entries.number(u64::from(named.line));
        if let Some(result) = result {
            self.refer(result)?;
        }
        for variable in &named.variables {
            if variable.role == Role::Parameter {
                self.variable(variable, function.code)?;
            }
        }
        self.scopes_in(0, function)?;
        self.close();
        Ok(())
    }

    /// Adds the scopes directly inside of one, each with its variable.
    fn scopes_in(&mut self, around: usize, function: &Described<'_>) -> Made<()> {
        // The scopes that are left to add, and `None` where one ends.
        let mut left: Vec<Option<usize>> = Vec::new();
        push_inside(&mut left, around, function.code);
        while let Some(next) = left.pop() {
            let Some(scope) = next else {
                self.close();
                continue;
            };
            self.start(Entry::Scope)?;
            let ranges = self.ranges.position()?;
            self.entries.word(ranges);
            let before = function.address - self.code.start;
            for (start, end) in function.code.ranges(scope) {
                self.ranges.long(before + u64::from(start));
                self.ranges.long(before + u64::from(end));
            }
            self.ranges.long(0);
            self.ranges.long(0);
            let variable = function.code.scopes.get(scope);
            let variable = variable.and_then(|scope| scope.variable);
            let variable = variable.and_then(|position| function.named.variables.get(position));
            if let Some(variable) = variable {
                self.variable(variable, function.code)?;
            }
            left.push(None);
            push_inside(&mut left, scope, function.code);
        }
        Ok(())
    }

    fn variable(&mut self, variable: &Variable, code: &Code) -> Made<()> {
        let entry = match variable.role {
            Role::Parameter => Entry::Parameter,
            Role::Inside => Entry::Variable,
        };
        self.start(entry)?;
        self.entries.text(&variable.name);
        self.refer(variable.ty)?;
        let offset = code.offsets.get(&variable.local).copied();
        let offset = offset.ok_or(Problem::Broken("a variable without a place"))?;
        // `DW_OP_fbreg`, the place in the frame.
        let mut place = Bytes::default();
        place.byte(0x91);
        place.signed(offset);
        if variable.held == Held::InCell {
            // `DW_OP_deref`, and `DW_OP_plus_uconst`: the first field of the object there.
            place.byte(0x06);
            place.byte(0x23);
            place.number(u64::try_from(asterion_abi::FIELDS).map_err(problem::too_large)?);
        }
        self.entries.block(&place)
    }

    /// Both sections, the entries and the ranges.
    pub(super) fn finish(mut self) -> Made<(Bytes, Bytes)> {
        self.close();
        for reference in &self.references {
            let position = usize::try_from(reference.ty.0).map_err(problem::too_large)?;
            let start = self.types.get(position).copied();
            let Place(start) = start.ok_or(Problem::Broken("a type that is not described"))?;
            self.entries.fill(reference.at, start)?;
        }
        self.entries.fill_length(self.length)?;
        Ok((self.entries, self.ranges))
    }
}

/// Puts the scopes directly inside of `around` on the list of those that are left, the first one
/// last, because the last one is taken first.
fn push_inside(left: &mut Vec<Option<usize>>, around: usize, code: &Code) {
    let scopes = code.scopes.iter().enumerate();
    let inside = scopes.filter(|(_, scope)| scope.around == Some(around));
    let inside: Vec<usize> = inside.map(|(position, _)| position).collect();
    left.extend(inside.into_iter().rev().map(Some));
}
