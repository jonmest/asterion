//! Compiles every function with Cranelift, and shows the code that Cranelift made.

use std::fmt::Write;

use asterion_abi::Machine;
use asterion_mir::{Program, SiteId};
use cranelift_codegen::binemit::Reloc;
use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::{ExternalName, Function, UserFuncName};
use cranelift_codegen::isa::{self, OwnedTargetIsa};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_codegen::{CompiledCode, Context, FinalizedRelocTarget};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};

use crate::function::{RESULTS, Translator, signature};
use crate::problem::{self, Made, Problem};
use crate::symbols::Symbol;

use super::layout::Layout;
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
    /// The calls that have a place in the code of the program.
    pub(super) calls: Vec<SiteCall>,
    /// The code that has a place, in its order.
    pub(super) lines: Vec<SiteLine>,
}

/// A part of the code of a function that has a place in the code of the program.
pub(super) struct SiteLine {
    /// Where it starts, from the start of the function.
    pub(super) start: u32,
    /// Where it ends.
    pub(super) end: u32,
    /// Its place.
    pub(super) site: SiteId,
}

/// A call of a function that has a place in the code of the program.
pub(super) struct SiteCall {
    /// Where the instruction after it is, from the start of the function.
    pub(super) after: u32,
    /// Its place.
    pub(super) site: SiteId,
}

/// Every function starts at a multiple of this many bytes in the image, so that the place of
/// its code in the lines that the processor fetches does not depend on the functions before it.
pub(super) const FUNCTION_ALIGNMENT: u64 = 32;

/// The image of a program for a machine: what `executable` puts after the start program.
///
/// # Errors
/// If Cranelift refuses the code, which is a mistake in the compiler.
pub fn compile(program: &Program, machine: Machine) -> Result<Vec<u8>, Problem> {
    let isa = target(machine)?;
    let mut builder_context = FunctionBuilderContext::new();
    let mut compiled = Vec::new();
    for (position, function) in program.functions.iter().enumerate() {
        let index = u32::try_from(position).map_err(problem::too_large)?;
        let func = translated(program, function, index, &mut builder_context)?;
        let context = compiled_context(&isa, func, &function.name, Disassembly::No)?;
        compiled.push(machine_code(&context, machine)?);
    }
    Layout::new(program, &compiled, machine)?.write(program, &compiled)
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
pub fn clif(program: &Program, machine: Machine) -> Result<String, Problem> {
    let isa = target(machine)?;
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

/// What Cranelift makes code for: the oldest processors of the machine, and code that runs at any
/// address.
fn target(machine: Machine) -> Made<OwnedTargetIsa> {
    let refused = |message: String| Problem::Refused {
        function: "the target".to_owned(),
        message,
    };
    let mut flags = settings::builder();
    let settings = [
        ("opt_level", "speed"),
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
    let builder = isa::lookup_by_name(name).map_err(|error| refused(error.to_string()))?;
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

fn machine_code(context: &Context, machine: Machine) -> Made<Compiled> {
    let names = context.func.params.user_named_funcs();
    let code = context.compiled_code().ok_or(Problem::Broken("code"))?;
    // The places of loops matter to processors whose instructions have different lengths.
    let lead = match machine {
        Machine::X64 => alignment_lead(code),
        Machine::Arm64 => 0,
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
    let calls = site_calls(code, lead);
    let places = code.buffer.get_srclocs_sorted().iter();
    let lines = places.filter(|place| !place.loc.is_default());
    let lines = lines.map(|place| SiteLine {
        start: place.start + lead,
        end: place.end + lead,
        site: SiteId(place.loc.bits()),
    });
    Ok(Compiled {
        bytes,
        references,
        calls,
        lines: lines.collect(),
    })
}

/// The calls in the code of a function that starts after `lead` bytes, with their places. The
/// place of a call is that of the code just before the address that it comes back to.
fn site_calls(code: &CompiledCode, lead: u32) -> Vec<SiteCall> {
    let places = code.buffer.get_srclocs_sorted();
    let calls = code.buffer.call_sites().filter_map(|call| {
        let next = places.partition_point(|place| place.start < call.ret_addr);
        let place = places.get(next.checked_sub(1)?)?;
        let site = place.loc;
        let is_there = call.ret_addr <= place.end && !site.is_default();
        is_there.then(|| SiteCall {
            after: call.ret_addr + lead,
            site: SiteId(site.bits()),
        })
    });
    calls.collect()
}
