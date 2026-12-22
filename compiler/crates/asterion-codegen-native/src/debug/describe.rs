//! Puts together what a debugger reads about a whole program.

use std::borrow::Cow;

use asterion_abi::Machine;
use asterion_mir::names::{Form, NamedFunction, NamedType, Names, TypeId};
use asterion_mir::{FunctionId, Program};

use super::code::{self, Code};
use super::executable::{self, Description, ENTRIES, ForTools, Start, Symbol, Within};
use super::frames::{self, Frames};
use super::info::{Described, Extent, Info, Whole};
use super::lines::{self, Files, IN_LIBRARIES, LIBRARIES, Lines};
use super::looks;
use crate::problem::{Made, Problem};

/// The machine code of a function that was built for a debugger.
pub(crate) struct Built<'program> {
    /// Where it starts in the image.
    pub(crate) start: u64,
    pub(crate) bytes: &'program [u8],
    pub(crate) code: &'program Code,
}

/// The executable of a program for a debugger: `image` after the start program, with what the
/// debugger reads.
pub(crate) fn for_debugger(
    program: &Program,
    built: &[Built<'_>],
    image: &[u8],
    start: &Start<'_>,
    machine: Machine,
) -> Made<Vec<u8>> {
    let names = program.names.as_ref();
    let names = names.ok_or(Problem::Broken("a program without names for a debugger"))?;
    let base = start.image(machine).address;
    let runtime = start.code()?;
    let main = program.main.and_then(|main| names.functions.get(&main));
    let entry = Whole {
        code: extent(&runtime, base, built)?,
        path: main.map_or("", |main| &main.path),
        folder: &names.folder,
        frame: frames::frame_register(machine),
        types: names.types.len(),
    };
    let mut tools = Tools {
        names,
        base,
        info: Info::new(&entry)?,
        lines: Lines::default(),
        files: Files::default(),
        frames: Frames::new(machine)?,
        symbols: Vec::new(),
    };
    let basic = tools.info.basic_types()?;
    for (id, ty) in (0..).map(TypeId).zip(&names.types) {
        tools.info.add_type(id, ty, &basic)?;
    }
    for code in runtime {
        if code.name == ENTRIES {
            tools.frames.add_entries(code.address, code.size)?;
        }
        tools.add_library(code)?;
    }
    let functions = program.functions.iter().zip(built);
    for (id, (function, built)) in (0..).map(FunctionId).zip(functions) {
        tools.add(id, &function.name, built)?;
    }
    executable::executable(start, image, tools.finish()?, machine)
}

/// Where the code is, from that of the runtime library to the end of the last function.
fn extent(runtime: &[Symbol<'_>], base: u64, built: &[Built<'_>]) -> Made<Extent> {
    let start = runtime.iter().map(|code| code.address).min();
    let start = start.unwrap_or(base);
    let end = match built.last() {
        Some(last) => base + last.start + u64::from(code::size_of(last.bytes)?),
        None => base,
    };
    Ok(Extent {
        start,
        size: end.saturating_sub(start),
    })
}

/// The parts of DWARF while they are written.
struct Tools<'program> {
    names: &'program Names,
    /// The address of the image.
    base: u64,
    info: Info,
    lines: Lines,
    files: Files<'program>,
    frames: Frames,
    symbols: Vec<Symbol<'program>>,
}

impl<'program> Tools<'program> {
    fn add(&mut self, id: FunctionId, name: &'program str, built: &Built<'program>) -> Made<()> {
        let address = self.base + built.start;
        let size = code::size_of(built.bytes)?;
        self.frames.add(address, built.bytes, built.code)?;
        let named = self.names.functions.get(&id);
        let symbol = Symbol {
            name: Cow::Borrowed(named.map_or(name, |named| &named.name)),
            address,
            size: u64::from(size),
            section: Within::Image,
        };
        let Some(named) = named else {
            return self.add_library(symbol);
        };
        self.symbols.push(symbol);
        let file = self.files.number(&named.path)?;
        let rows = lines::rows(named, built.code);
        self.lines.add(address, u64::from(size), file, &rows);
        let described = Described {
            address,
            size,
            named,
            file,
            code: built.code,
        };
        self.info.function(&described, self.result(named))
    }

    /// Adds code of the libraries: a function of the standard library, or all of the runtime library.
    fn add_library(&mut self, mut code: Symbol<'program>) -> Made<()> {
        let file = self.files.number(LIBRARIES)?;
        self.lines.add(code.address, code.size, file, &IN_LIBRARIES);
        // A name that no function of a program can have, by which lldb knows what to pass over.
        let name = format!("the library's {}", code.name);
        self.info.library(&name, code.address, code.size)?;
        code.name = Cow::Owned(name);
        self.symbols.push(code);
        Ok(())
    }

    /// The type of the result, if a debugger can find it: a number with a point is not where the C
    /// calling convention puts one.
    fn result(&self, named: &NamedFunction) -> Option<TypeId> {
        let id = named.result?;
        let described: &NamedType = self.names.types.get(usize::try_from(id.0).ok()?)?;
        let is_float = matches!(described.form, Form::Number(number) if number.is_float());
        (!is_float).then_some(id)
    }

    fn finish(self) -> Made<ForTools<'program>> {
        let described = |section, content| Description { section, content };
        let (entries, ranges) = self.info.finish()?;
        Ok(ForTools {
            described: vec![
                described(".debug_info", entries),
                described(".debug_abbrev", looks::looks()),
                described(".debug_line", self.lines.finish(&self.files)?),
                described(".debug_ranges", ranges),
                described(".debug_frame", self.frames.finish()),
            ],
            symbols: self.symbols,
        })
    }
}
