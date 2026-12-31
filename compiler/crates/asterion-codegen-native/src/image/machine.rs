//! Compiles every function with Cranelift, and shows the code that Cranelift made.

use std::fmt::Write;

use asterion_abi::{Machine, X64_NEEDS};
use asterion_mir::{FunctionId, Program, Site, SiteId};
use asterion_span::Cores;
use cranelift_codegen::binemit::Reloc;
use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::{ExternalName, Function, UserFuncName};
use cranelift_codegen::isa::{self, OwnedTargetIsa};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_codegen::{CodegenError, CompiledCode, Context, FinalizedRelocTarget};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};

use crate::debug::{self, Built, Code, Start, Watched};
use crate::function::{RESULTS, Translator, signature};
use crate::problem::{self, Made, Problem};
use crate::symbols::Symbol;

use super::layout::{self, Layout};
use super::locations::{self, Part};
use super::placement::{alignment_lead, no_operations};

/// A reference from code to a place in the image.
pub(super) struct Reference {
    /// Where it is, from the start of the function.
    pub(super) offset: u64,
    /// How it is written.
    pub(super) kind: Reloc,
    /// What it refers to.
    pub(super) symbol: Symbol,
    /// What is added to the address.
    pub(super) addend: i64,
}

/// The machine code of a function.
pub(super) struct Compiled {
    /// The code. For a function with a loop it starts with no-operation instructions, which move
    /// the loop to a place where the processor runs it fast (see `placement`).
    pub(super) bytes: Vec<u8>,
    pub(super) references: Vec<Reference>,
    /// The code that has a place, in its order.
    pub(super) lines: Vec<SiteLine>,
    /// What a debugger has to know, in a program that is built for one.
    pub(super) code: Option<Code>,
}

/// A part of the code of a function that has a place in the code of the program.
pub(super) struct SiteLine {
    /// Where it starts, from the start of the function.
    pub(super) start: u32,
    /// Its place, or that of the code before it.
    pub(super) site: SiteId,
    /// Which of the two.
    pub(super) part: Part,
    /// Whether it calls something, so that a panic can come from it.
    pub(super) has_calls: bool,
}

/// Every function starts at a multiple of this many bytes in the image, so that the place of
/// its code in the lines that the processor fetches does not depend on the functions before it.
pub(super) const FUNCTION_ALIGNMENT: u64 = 32;

/// How many functions a processor takes at once. Most take a tenth of a millisecond to ten, so the largest
/// ones have others beside them, and a program with a handful of functions starts no thread.
const TOGETHER: usize = 8;

/// The image of a program for a machine: what `executable` puts after the start program.
///
/// # Errors
/// If Cranelift refuses the code, which is a mistake in the compiler.
pub fn compile(program: &Program, machine: Machine, cores: Cores) -> Result<Vec<u8>, Problem> {
    let compiled = functions(program, machine, cores)?;
    Layout::new(program, &compiled, machine)?.write(program, &compiled)
}

/// The executable of a program for a debugger, which begins with the start program `start`. The
/// program was lowered for one (PRG-76).
///
/// # Errors
/// If Cranelift refuses the code, or the start program is not an executable, which are mistakes in
/// the compiler.
pub fn executable_for_debugger(
    program: &Program,
    start: &[u8],
    machine: Machine,
    cores: Cores,
) -> Result<Vec<u8>, Problem> {
    let compiled = functions(program, machine, cores)?;
    let layout = Layout::new(program, &compiled, machine)?;
    let image = layout.write(program, &compiled)?;
    let mut built = Vec::new();
    for (function, start) in compiled.iter().zip(layout.functions()) {
        let code = function.code.as_ref();
        built.push(Built {
            start: *start,
            bytes: &function.bytes,
            code: code.ok_or(Problem::Broken("code that no debugger knows"))?,
        });
    }
    let start = Start::read(start)?;
    let mut bytes = debug::for_debugger(program, &built, &image, &start, machine)?;
    bytes.extend(layout::trailer(start.image(machine).place, &image));
    Ok(bytes)
}

/// The machine code of every function, in their order. That of one depends on no other.
fn functions(program: &Program, machine: Machine, cores: Cores) -> Made<Vec<Compiled>> {
    let target = target(machine, program)?;
    let parts = program.functions.chunks(TOGETHER).enumerate().collect();
    let compiled = cores.map(parts, |(part, functions)| {
        some_functions(program, &target, part * TOGETHER, functions)
    });
    let compiled: Vec<Vec<Compiled>> = compiled.into_iter().collect::<Made<_>>()?;
    Ok(compiled.into_iter().flatten().collect())
}

/// The machine code of some functions that follow each other, from the one at position `first`.
fn some_functions(
    program: &Program,
    target: &Target,
    first: usize,
    functions: &[asterion_mir::Function],
) -> Made<Vec<Compiled>> {
    let mut builder_context = FunctionBuilderContext::new();
    let mut compiled = Vec::new();
    for (position, function) in (first..).zip(functions) {
        let index = u32::try_from(position).map_err(problem::too_large)?;
        let (func, watched) = translated(program, function, index, &mut builder_context)?;
        let context = compiled_context(&target.isa, func, &function.name, Disassembly::No)?;
        compiled.push(machine_code(&context, target, watched, &program.sites)?);
    }
    Ok(compiled)
}

/// The function in Cranelift IR, before Cranelift changes it.
fn translated(
    program: &Program,
    function: &asterion_mir::Function,
    index: u32,
    builder_context: &mut FunctionBuilderContext,
) -> Made<(Function, Option<Watched>)> {
    let mut func = Function::with_name_signature(
        UserFuncName::user(0, index),
        signature(function.parameters.len(), RESULTS),
    );
    locations::prepare(&mut func);
    let builder = FunctionBuilder::new(&mut func, builder_context);
    let named = program.names.as_ref();
    let named = named.and_then(|names| names.functions.get(&FunctionId(index)));
    let watched = Translator::new(program, function, builder, named).translate()?;
    Ok((func, watched))
}

/// The Cranelift IR of every function after Cranelift optimized it, and the instructions it chose
/// before the registers are named, as text (`ASTERION_DEBUG_CLIF`).
///
/// # Errors
/// If the MIR is not as the lowering should have made it, or Cranelift refuses the code.
pub fn clif(program: &Program, machine: Machine) -> Result<String, Problem> {
    let target = target(machine, program)?;
    let mut builder_context = FunctionBuilderContext::new();
    let mut text = String::new();
    for (position, function) in program.functions.iter().enumerate() {
        let index = u32::try_from(position).map_err(problem::too_large)?;
        let (func, _) = translated(program, function, index, &mut builder_context)?;
        let context = compiled_context(&target.isa, func, &function.name, Disassembly::Yes)?;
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
        let (func, _) = translated(program, function, 0, &mut builder_context)?;
        size.blocks += func.layout.blocks().count();
        size.instructions += func
            .layout
            .blocks()
            .map(|block| func.layout.block_insts(block).count())
            .sum::<usize>();
    }
    Ok(size)
}

/// What Cranelift makes code for.
struct Target {
    machine: Machine,
    isa: OwnedTargetIsa,
}

/// The target for a machine: the oldest processors that a program runs on (`X64_NEEDS`), and code that runs at any
/// address. For a debugger, every line keeps its code. A debug build of the compiler has Cranelift
/// check its code after its own steps as well (decision 0113).
fn target(machine: Machine, program: &Program) -> Made<Target> {
    let refused = |message: String| Problem::Refused {
        function: "the target".to_owned(),
        message,
    };
    let mut flags = settings::builder();
    let optimized = if program.names.is_some() {
        "none"
    } else {
        "speed"
    };
    let checks_steps = if cfg!(debug_assertions) {
        "true"
    } else {
        "false"
    };
    let settings = [
        ("opt_level", optimized),
        ("enable_verifier", checks_steps),
        ("preserve_frame_pointers", "true"),
        ("machine_code_cfg_info", "true"),
    ];
    for (name, value) in settings {
        flags
            .set(name, value)
            .map_err(|error| refused(error.to_string()))?;
    }
    let name = match machine {
        Machine::X64 => "x86_64-unknown-linux",
        Machine::Arm64 => "aarch64-unknown-linux",
    };
    let mut builder = isa::lookup_by_name(name).map_err(|error| refused(error.to_string()))?;
    if machine == Machine::X64 {
        for needed in X64_NEEDS {
            let name = format!("has_{}", needed.replace('.', ""));
            let enabled = builder.enable(&name);
            enabled.map_err(|error| refused(format!("{name}: {error}")))?;
        }
    }
    let isa = builder.finish(settings::Flags::new(flags));
    let isa = isa.map_err(|error| refused(error.to_string()))?;
    Ok(Target { machine, isa })
}

/// Whether Cranelift keeps the text of the instructions it chose.
#[derive(Clone, Copy)]
enum Disassembly {
    No,
    Yes,
}

/// Compiles a function. Cranelift always checks first what it gets, because a mistake there is one of
/// ours, and code made from it would do something else than the program says.
fn compiled_context(
    isa: &OwnedTargetIsa,
    func: Function,
    name: &str,
    disassembly: Disassembly,
) -> Made<Context> {
    let mut context = Context::for_function(func);
    context.set_disasm(matches!(disassembly, Disassembly::Yes));
    let refused = |error: CodegenError| Problem::Refused {
        function: name.to_owned(),
        message: format!("{error:?}"),
    };
    context
        .verify(isa.as_ref())
        .map_err(|errors| refused(CodegenError::Verifier(errors)))?;
    context
        .compile(isa.as_ref(), &mut ControlPlane::default())
        .map_err(|error| refused(error.inner))?;
    Ok(context)
}

fn machine_code(
    context: &Context,
    target: &Target,
    watched: Option<Watched>,
    sites: &[Site],
) -> Made<Compiled> {
    let names = context.func.params.user_named_funcs();
    let code = context.compiled_code().ok_or(Problem::Broken("code"))?;
    // The places of loops matter to processors whose instructions have different lengths.
    let lead = match target.machine {
        Machine::X64 if watched.is_none() => alignment_lead(code),
        Machine::X64 | Machine::Arm64 => 0,
    };
    let mut bytes = no_operations(lead);
    bytes.extend_from_slice(code.code_buffer());
    let mut references = Vec::new();
    for relocation in code.buffer.relocs() {
        let FinalizedRelocTarget::ExternalName(ExternalName::User(reference)) = &relocation.target
        else {
            return Err(Problem::Relocation(format!("{:?}", relocation.target)));
        };
        let name = names.get(*reference).ok_or(Problem::Broken("a name"))?;
        let symbol = Symbol::from_name(name).ok_or(Problem::Broken("a symbol"))?;
        references.push(Reference {
            offset: u64::from(relocation.offset) + u64::from(lead),
            kind: relocation.kind,
            symbol,
            addend: relocation.addend,
        });
    }
    Ok(Compiled {
        bytes,
        references,
        lines: site_lines(code, lead, watched.as_ref()),
        code: watched
            .map(|watched| Code::new(watched, sites, code, lead, &target.isa))
            .transpose()?,
    })
}

/// The code with places in a function that starts after `lead` bytes, in its order, which is also
/// that in which Cranelift lists the calls.
fn site_lines(code: &CompiledCode, lead: u32, watched: Option<&Watched>) -> Vec<SiteLine> {
    let mut calls = code
        .buffer
        .call_sites()
        .map(|call| call.ret_addr)
        .peekable();
    let mut lines = Vec::new();
    for place in code.buffer.get_srclocs_sorted() {
        let mut has_calls = false;
        // The place of a call is that of the code just before the address that it comes back to.
        while let Some(after) = calls.next_if(|after| *after <= place.end) {
            has_calls |= after > place.start;
        }
        let found = match watched {
            Some(watched) => watched.place(place.loc),
            None => locations::read(place.loc),
        };
        if let Some((site, part)) = found {
            lines.push(SiteLine {
                start: place.start + lead,
                site,
                part,
                has_calls,
            });
        }
    }
    lines
}
