//! Compiles every function, and lays out the image: the header, the code, and the data with the
//! table of the runtime library, the values outside of functions, the static objects, the tests,
//! and the fixups (see `asterion-abi`, `image.rs`).

use std::fmt::Write;
use std::mem;

use asterion_abi::{HEADER_SIZE, Header, PAGE, RuntimeFunction, TRAILER_SIZE, Trailer};
use asterion_mir::{Program, Static};
use cranelift_codegen::binemit::Reloc;
use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::{ExternalName, Function, UserFuncName};
use cranelift_codegen::isa::{self, OwnedTargetIsa};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_codegen::{Context, FinalizedRelocTarget};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};

use crate::function::{RESULTS, Translator, signature};
use crate::image_statics::{self, Word};
use crate::problem::{self, Made, Problem};
use crate::symbols::Symbol;

/// A reference from code to a place in the image.
struct Reference {
    /// Where it is, from the start of the function.
    offset: u64,
    /// How it is written.
    kind: Reloc,
    /// What it refers to.
    symbol: Symbol,
    /// What is added to the address.
    addend: i64,
}

/// The machine code of a function.
struct Compiled {
    bytes: Vec<u8>,
    references: Vec<Reference>,
}

/// The image of a program: what `executable` puts after the start program.
///
/// # Errors
/// If Cranelift refuses the code, which is a mistake in the compiler.
pub fn compile(program: &Program) -> Result<Vec<u8>, Problem> {
    let isa = target()?;
    let mut builder_context = FunctionBuilderContext::new();
    let mut compiled = Vec::new();
    for (position, function) in program.functions.iter().enumerate() {
        let index = u32::try_from(position).map_err(problem::too_large)?;
        let func = translated(program, function, index, &mut builder_context)?;
        let context = compiled_context(&isa, func, &function.name, Disassembly::No)?;
        compiled.push(machine_code(&context)?);
    }
    Layout::new(program, &compiled)?.write(program, &compiled)
}

/// The function in Cranelift IR, before Cranelift changes it.
fn translated(
    program: &Program,
    function: &asterion_mir::Function,
    index: u32,
    builder_context: &mut FunctionBuilderContext,
) -> Made<Function> {
    let mut func = Function::with_name_signature(
        UserFuncName::user(0, index),
        signature(function.parameters.len(), RESULTS),
    );
    let builder = FunctionBuilder::new(&mut func, builder_context);
    Translator::new(program, function, builder).translate()?;
    Ok(func)
}

/// The Cranelift IR of every function after Cranelift optimized it, and the instructions it chose
/// before the registers are named, as text (`ASTERION_DEBUG_CLIF`).
///
/// # Errors
/// If the MIR is not as the lowering should have made it, or Cranelift refuses the code.
pub fn clif(program: &Program) -> Result<String, Problem> {
    let isa = target()?;
    let mut builder_context = FunctionBuilderContext::new();
    let mut text = String::new();
    for (position, function) in program.functions.iter().enumerate() {
        let index = u32::try_from(position).map_err(problem::too_large)?;
        let func = translated(program, function, index, &mut builder_context)?;
        let context = compiled_context(&isa, func, &function.name, Disassembly::Yes)?;
        let machine = context
            .compiled_code()
            .and_then(|code| code.vcode.as_deref())
            .unwrap_or_default();
        writeln!(
            text,
            "; f{index} {}\n{}\n; instructions\n{machine}",
            function.name, context.func
        )
        .map_err(|_| Problem::Broken("a write to a string"))?;
    }
    Ok(text)
}

/// How much code Cranelift gets for a program: the count that shows whether a change of the
/// translation makes the code smaller, which the time of a build shows only roughly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    /// The blocks of all functions.
    pub blocks: usize,
    /// The instructions of all functions.
    pub instructions: usize,
}

/// The size of the code that `compile` gives to Cranelift for a program, before Cranelift
/// changes it.
///
/// # Errors
/// If the MIR is not as the lowering should have made it.
pub fn size(program: &Program) -> Result<Size, Problem> {
    let mut builder_context = FunctionBuilderContext::new();
    let mut size = Size {
        blocks: 0,
        instructions: 0,
    };
    for function in &program.functions {
        let func = translated(program, function, 0, &mut builder_context)?;
        size.blocks += func.layout.blocks().count();
        size.instructions += func
            .layout
            .blocks()
            .map(|block| func.layout.block_insts(block).count())
            .sum::<usize>();
    }
    Ok(size)
}

/// x86-64, for code that runs at any address.
fn target() -> Made<OwnedTargetIsa> {
    let refused = |message: String| Problem::Refused {
        function: "the target".to_owned(),
        message,
    };
    let mut flags = settings::builder();
    for (name, value) in [("opt_level", "speed"), ("preserve_frame_pointers", "true")] {
        flags
            .set(name, value)
            .map_err(|error| refused(error.to_string()))?;
    }
    let builder =
        isa::lookup_by_name("x86_64-unknown-linux").map_err(|error| refused(error.to_string()))?;
    builder
        .finish(settings::Flags::new(flags))
        .map_err(|error| refused(error.to_string()))
}

/// Whether Cranelift keeps the text of the instructions it chose.
#[derive(Clone, Copy)]
enum Disassembly {
    No,
    Yes,
}

fn compiled_context(
    isa: &OwnedTargetIsa,
    func: Function,
    name: &str,
    disassembly: Disassembly,
) -> Made<Context> {
    let mut context = Context::for_function(func);
    context.set_disasm(matches!(disassembly, Disassembly::Yes));
    context
        .compile(isa.as_ref(), &mut ControlPlane::default())
        .map_err(|error| Problem::Refused {
            function: name.to_owned(),
            message: format!("{:?}", error.inner),
        })?;
    Ok(context)
}

fn machine_code(context: &Context) -> Made<Compiled> {
    let names = context.func.params.user_named_funcs();
    let code = context.compiled_code().ok_or(Problem::Broken("code"))?;
    let bytes = code.code_buffer().to_vec();
    let mut references = Vec::new();
    for relocation in code.buffer.relocs() {
        let FinalizedRelocTarget::ExternalName(ExternalName::User(reference)) = &relocation.target
        else {
            return Err(Problem::Relocation(format!("{:?}", relocation.target)));
        };
        let name = names.get(*reference).ok_or(Problem::Broken("a name"))?;
        let symbol = Symbol::from_name(name).ok_or(Problem::Broken("a symbol"))?;
        references.push(Reference {
            offset: u64::from(relocation.offset),
            kind: relocation.kind,
            symbol,
            addend: relocation.addend,
        });
    }
    Ok(Compiled { bytes, references })
}

/// Where everything is in the image.
struct Layout {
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
    end: u64,
}

impl Layout {
    fn new(program: &Program, compiled: &[Compiled]) -> Made<Layout> {
        let mut at = PAGE;
        let mut functions = Vec::new();
        for function in compiled {
            at = at.next_multiple_of(16);
            functions.push(at);
            at += u64::try_from(function.bytes.len()).map_err(problem::too_large)?;
        }
        let code_size = at - PAGE;
        let data = at.next_multiple_of(PAGE);
        let table = data;
        let globals = table + 8 * count(RuntimeFunction::ALL.len())?;
        let statics_start = globals + 8 * u64::from(program.globals);
        let mut at = statics_start;
        let mut statics = Vec::new();
        for object in &program.statics {
            statics.push(at);
            at += static_size(object)?;
        }
        let tests = at;
        let end = tests + 24 * count(program.tests.len())?;
        Ok(Layout {
            functions,
            code_size,
            data,
            table,
            globals,
            statics,
            statics_start,
            tests,
            end,
        })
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

    fn write(&self, program: &Program, compiled: &[Compiled]) -> Made<Vec<u8>> {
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
        self.finish(program, image)
    }

    fn resolve(&self, image: &mut Image, start: u64, reference: &Reference) -> Made<()> {
        let at = start + reference.offset;
        let target = self.place(reference.symbol)?.cast_signed() + reference.addend;
        let kind = reference.kind;
        if matches!(
            kind,
            Reloc::X86PCRel4 | Reloc::X86CallPCRel4 | Reloc::X86CallPLTRel4
        ) {
            let distance = i32::try_from(target - at.cast_signed()).map_err(problem::too_large)?;
            return image.put(at, &distance.to_le_bytes());
        }
        if kind == Reloc::Abs8 {
            return image.address(at, target.cast_unsigned());
        }
        Err(Problem::Relocation(format!("{kind:?}")))
    }

    fn write_static(&self, image: &mut Image, start: u64, object: &Static) -> Made<()> {
        let words = image_statics::words(object, |symbol| self.place(symbol))?;
        for (position, word) in words.into_iter().enumerate() {
            let at = start + 8 * count(position)?;
            match word {
                Word::Plain(bytes) => image.put(at, &bytes)?,
                Word::Address(place) => image.address(at, place)?,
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
            code: PAGE,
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
        };
        image.put(0, &header.bytes())?;
        let size = image
            .bytes
            .len()
            .next_multiple_of(usize::try_from(PAGE).map_err(problem::too_large)?);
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

    /// Writes a place in the image, to which the loader adds the address of the image.
    fn address(&mut self, at: u64, place: u64) -> Made<()> {
        self.fixups.push(at);
        self.put(at, &place.to_le_bytes())
    }
}

fn static_size(object: &Static) -> Made<u64> {
    let words = image_statics::words(object, |_| Ok(0))?;
    Ok(8 * count(words.len())?)
}

fn count(number: usize) -> Made<u64> {
    u64::try_from(number).map_err(problem::too_large)
}

fn index(number: u32) -> Made<usize> {
    usize::try_from(number).map_err(problem::too_large)
}

/// The executable: the start program, the image at the next page, and the trailer.
#[must_use]
pub fn executable(start: &[u8], image: &[u8]) -> Vec<u8> {
    let page = usize::try_from(PAGE).unwrap_or(4096);
    let mut bytes = start.to_vec();
    bytes.resize(bytes.len().next_multiple_of(page), 0);
    let trailer = Trailer {
        image: u64::try_from(bytes.len()).unwrap_or_default(),
        size: u64::try_from(image.len()).unwrap_or_default(),
        functions: u64::try_from(RuntimeFunction::ALL.len()).unwrap_or_default(),
    };
    bytes.extend_from_slice(image);
    bytes.extend_from_slice(&trailer.bytes());
    debug_assert_eq!(trailer.bytes().len(), TRAILER_SIZE);
    debug_assert!(HEADER_SIZE <= page);
    bytes
}
