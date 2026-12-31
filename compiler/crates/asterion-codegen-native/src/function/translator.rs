//! Translates one MIR function to Cranelift: its statements, with their control flow in
//! `control.rs`.

use asterion_abi::{PANICKED, RuntimeFunction};
use asterion_mir::names::NamedFunction;
use asterion_mir::ownership;
use asterion_mir::{Block as MirBlock, Convention, Function, LabelId, LocalId, Program, Statement};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{
    AbiParam, Block, ExtFuncData, ExternalName, FuncRef, GlobalValueData, InstBuilder, MemFlags,
    Signature, SourceLoc, TrapCode, Value,
};
use cranelift_codegen::isa::CallConv;
use cranelift_frontend::{FunctionBuilder, Variable};
use std::mem;

use super::control::Jump;

use super::exits::Exits;
use super::once::{self, Times};
use crate::debug::{Watch, Watched};
use crate::facts;
use crate::image::locations;
use crate::problem::{Made, Problem};
use crate::symbols::Symbol;
use crate::values;

/// The trap after code that never comes back.
pub(crate) const UNREACHABLE: TrapCode = TrapCode::unwrap_user(1);

/// The signature of a function with `parameters` words that gives back `results` words.
pub(crate) fn signature(parameters: usize, results: usize) -> Signature {
    let mut signature = Signature::new(CallConv::SystemV);
    signature
        .params
        .extend((0..parameters).map(|_| AbiParam::new(I64)));
    signature
        .returns
        .extend((0..results).map(|_| AbiParam::new(I64)));
    signature
}

/// How many words a function of MIR gives back: a value and a stop signal (ARC-26).
pub(crate) const RESULTS: usize = 2;

/// A loop or block that jumps can leave.
pub(super) struct Label {
    pub(super) id: LabelId,
    /// Where `Continue` goes.
    pub(super) header: Block,
    /// Where `Break` goes.
    pub(super) after: Block,
}

/// The translation of one function.
pub(crate) struct Translator<'program, 'builder> {
    /// The whole program.
    pub(crate) program: &'program Program,
    /// The function.
    pub(crate) function: &'program Function,
    /// Where the code goes.
    pub(crate) builder: FunctionBuilder<'builder>,
    /// Where the value of each local is.
    places: Vec<Place>,
    /// The labels around the current statement, the innermost last.
    pub(super) labels: Vec<Label>,
    /// The call just before, for `Stopped`.
    pub(crate) last_call: Option<LastCall>,
    /// While a value is translated: the block that its panics go to, with the message.
    pub(crate) panic_block: Option<Block>,
    /// The blocks of panics that no `Stopped` took yet, which end in a trap if none does.
    pub(super) unchecked: Vec<Block>,
    /// The ways out that several checks share.
    pub(super) exits: Exits,
    /// Whether the code being translated is rarely run: the code after a stop signal, and a
    /// block that ends in a panic or leaves the function. There each change of a count is one
    /// call of the runtime library, not the code of the fast case inline.
    pub(crate) cold: bool,
    /// What checks of the function cannot fail, from local facts.
    pub(crate) safety: facts::Safety,
    /// The local whose value is being translated, for its safety entry.
    pub(crate) current: Option<LocalId>,
    /// The place of the code that is translated.
    pub(crate) location: SourceLoc,
    /// What a debugger has to know, in a program that is built for one.
    pub(super) watch: Option<Watch<'program>>,
}

/// Where the value of a local is.
#[derive(Clone, Copy)]
enum Place {
    /// It gets its value once: nothing before that, and this value everywhere after it.
    Once(Option<Value>),
    /// The same for an object of the program that nobody counts.
    Static(Option<Value>),
    /// It gets a value again and again.
    Variable(Variable),
}

/// A value that gave back a stop signal besides it (ARC-26).
#[derive(Clone, Copy)]
pub(crate) struct LastCall {
    /// The local that got the value.
    pub(crate) local: LocalId,
    /// How the signal came.
    pub(crate) given: Given,
}

/// How a value gave its stop signal.
#[derive(Clone, Copy)]
pub(crate) enum Given {
    /// A call gave back a value and a signal.
    Pair {
        /// The value.
        value: Value,
        /// The stop signal.
        signal: Value,
    },
    /// The code of the value went to this block, with the message, when it panicked inside
    /// `catch_panic` (MOD-30).
    Panicked(Block),
}

impl<'program, 'builder> Translator<'program, 'builder> {
    /// Starts the translation of a function.
    pub(crate) fn new(
        program: &'program Program,
        function: &'program Function,
        mut builder: FunctionBuilder<'builder>,
        named: Option<&'program NamedFunction>,
    ) -> Self {
        let is_watched = program.names.is_some();
        let given = once::locals(function).into_iter();
        let places = given.map(|given| match given {
            Times::Once => Place::Once(None),
            Times::Static => Place::Static(None),
            Times::Never | Times::Again => Place::Variable(builder.declare_var(I64)),
        });
        let places = places.collect();
        let watch = is_watched.then(|| Watch::new(named, &program.sites, &mut builder));
        Translator {
            program,
            function,
            builder,
            places,
            labels: Vec::new(),
            last_call: None,
            panic_block: None,
            unchecked: Vec::new(),
            exits: Exits::default(),
            cold: false,
            safety: facts::analyze(function),
            current: None,
            location: SourceLoc::default(),
            watch,
        }
    }

    /// Translates the whole function, and gives back what a debugger has to know.
    pub(crate) fn translate(mut self) -> Made<Option<Watched>> {
        let entry = self.builder.create_block();
        self.builder.append_block_params_for_function_params(entry);
        self.enter(entry);
        let parameters = self.builder.block_params(entry).to_vec();
        let zero = self.builder.ins().iconst(I64, 0);
        for place in &self.places {
            if let Place::Variable(variable) = place {
                self.builder.def_var(*variable, zero);
            }
        }
        self.locate(SourceLoc::default());
        for slot in self.watch.as_ref().map(Watch::slots).unwrap_or_default() {
            self.builder.ins().stack_store(zero, slot, 0);
        }
        for (local, value) in self.function.parameters.iter().zip(parameters) {
            self.set(*local, value)?;
        }
        self.block(&self.function.body)?;
        if !self.is_ended() {
            self.builder.ins().trap(UNREACHABLE);
        }
        for unchecked in mem::take(&mut self.unchecked) {
            self.enter(unchecked);
            self.builder.ins().trap(UNREACHABLE);
        }
        self.write_exits()?;
        self.builder.seal_all_blocks();
        self.builder.finalize();
        Ok(self.watch.map(Watch::finish))
    }

    /// Says where the code that comes next is.
    fn locate(&mut self, location: SourceLoc) {
        self.location = location;
        let number = match &mut self.watch {
            Some(watch) => watch.mark(location),
            None => location,
        };
        self.builder.set_srcloc(number);
    }

    /// The value of a local.
    pub(crate) fn get(&mut self, local: LocalId) -> Made<Value> {
        match *self.place_of(local)? {
            Place::Once(Some(value)) | Place::Static(Some(value)) => Ok(value),
            // Only in code that is never reached.
            Place::Once(None) | Place::Static(None) => Ok(self.builder.ins().iconst(I64, 0)),
            Place::Variable(variable) => Ok(self.builder.use_var(variable)),
        }
    }

    /// Gives a local a value.
    pub(crate) fn set(&mut self, local: LocalId, value: Value) -> Made<()> {
        match self.place_of(local)? {
            Place::Once(once) | Place::Static(once) => *once = Some(value),
            Place::Variable(variable) => {
                let variable = *variable;
                self.builder.def_var(variable, value);
            }
        }
        if let Some(slot) = self.watch.as_ref().and_then(|watch| watch.slot(local)) {
            self.builder.ins().stack_store(value, slot, 0);
        }
        Ok(())
    }

    /// Says that a call was stopped, in the code that runs then: its local is zero there. If that
    /// code does not name the local, there is nothing to say.
    pub(super) fn set_stopped(&mut self, call: LocalId) -> Made<()> {
        if let Place::Once(_) | Place::Static(_) = self.place_of(call)? {
            return Ok(());
        }
        let zero = self.builder.ins().iconst(I64, 0);
        self.set(call, zero)
    }

    /// Whether a local holds an object of the program, which nobody counts.
    pub(crate) fn is_static(&mut self, local: LocalId) -> Made<bool> {
        Ok(matches!(self.place_of(local)?, Place::Static(_)))
    }

    fn place_of(&mut self, LocalId(local): LocalId) -> Made<&mut Place> {
        let position = usize::try_from(local).map_err(|_| Problem::Broken("a local"))?;
        let found = self.places.get_mut(position);
        found.ok_or(Problem::Broken("a local that does not exist"))
    }

    /// Whether the current block has ended, so that code after it is never reached.
    pub(super) fn is_ended(&self) -> bool {
        let Some(block) = self.builder.current_block() else {
            return true;
        };
        let last = self.builder.func.layout.last_inst(block);
        last.is_some_and(|inst| self.builder.func.dfg.insts[inst].opcode().is_terminator())
    }

    /// Continues in a new block that nothing jumps to, after code that ended its block.
    fn after_end(&mut self) {
        let next = self.builder.create_block();
        self.enter(next);
    }

    pub(super) fn block(&mut self, MirBlock(statements): &MirBlock) -> Made<()> {
        let outside = self.cold;
        let scope = self.watch.as_ref().map(Watch::scope);
        let rare = values::rare_from(statements);
        for (position, statement) in statements.iter().enumerate() {
            if self.is_ended() {
                self.after_end();
            }
            self.cold = outside || rare.is_some_and(|first| position >= first);
            let location = self.location;
            self.statement(statement)?;
            if let (Some(watch), Statement::Let(local, _) | Statement::Declare(local)) =
                (&mut self.watch, statement)
            {
                watch.given(*local);
                self.locate(self.location);
            }
            if !matches!(statement, Statement::Let(..)) {
                // The code after a branch or a loop does not belong to the last code inside of it. Where nothing
                // before it has a place, it says at least that it comes after that code.
                let inside = self.location;
                self.locate(if location.is_default() {
                    locations::after(inside)
                } else {
                    location
                });
            }
        }
        if let (Some(watch), Some(scope)) = (&mut self.watch, scope) {
            watch.leave_to(scope);
            self.locate(self.location);
        }
        self.cold = outside;
        Ok(())
    }

    /// Translates the code of an arm that starts in `start`, and marks `start` as cold for
    /// Cranelift if the arm ends in a panic or leaves the function.
    pub(super) fn arm(&mut self, start: Block, code: &MirBlock) -> Made<()> {
        if values::rare_from(&code.0) == Some(0) {
            self.builder.set_cold_block(start);
        }
        self.enter(start);
        self.block(code)
    }

    fn statement(&mut self, statement: &Statement) -> Made<()> {
        match statement {
            Statement::Let(local, value) => self.let_statement(*local, value),
            // Zero until `Set`, also in a loop that ran before: a way out that leaves before the
            // value is set drops nothing.
            Statement::Declare(local) => {
                let zero = self.builder.ins().iconst(I64, 0);
                self.set(*local, zero)
            }
            Statement::Set(local, from) => {
                let value = self.get(*from)?;
                self.set(*local, value)
            }
            Statement::SetGlobal(global, from) => {
                let value = self.get(*from)?;
                let place = self.global_place(global.0);
                self.builder.ins().store(trusted(), value, place, 0);
                Ok(())
            }
            Statement::If {
                condition,
                then,
                otherwise,
            } => self.branch(*condition, then, otherwise),
            Statement::Switch { value, cases } => self.switch(*value, cases),
            Statement::Loop(label, body) => self.repeat(*label, body),
            Statement::Labeled(label, body) => self.labeled(*label, body),
            Statement::Break(label) => self.jump_to(*label, Jump::Break),
            Statement::Continue(label) => self.jump_to(*label, Jump::Continue),
            Statement::Return(local) => self.leave(*local),
            Statement::Stopped {
                value,
                signal,
                then,
            } => self.stopped(*value, *signal, then),
            Statement::Unwind { value, signal } => {
                let (value, signal) = (self.get(*value)?, self.get(*signal)?);
                self.builder.ins().return_(&[value, signal]);
                Ok(())
            }
            Statement::SetField {
                object,
                field,
                value,
            } => self.set_field(*object, *field, *value),
            Statement::Panic(message, site) => {
                if let Some(site) = site {
                    self.locate(locations::of_value(*site));
                }
                self.panic(*message)
            }
            Statement::Dup(local) => self.dup(*local),
            Statement::Drop(local) => self.drop_local(*local),
        }
    }

    fn let_statement(&mut self, local: LocalId, value: &asterion_mir::Value) -> Made<()> {
        self.panic_block = None;
        if ownership::gives_signal(value) {
            self.last_call = None;
        }
        self.current = Some(local);
        let location = self.location(local);
        self.locate(location);
        if let Some(slot) = (self.watch.as_mut()).and_then(|watch| watch.starts_line(location)) {
            let zero = self.builder.ins().iconst(I64, 0);
            self.builder.ins().stack_store(zero, slot, 0);
        }
        let result = self.value(local, value);
        self.current = None;
        // Its place in the frame is a part of the value: `let a = 1` may have no other code.
        let value = result?;
        self.set(local, value)?;
        self.locate(locations::after(location));
        if let Some(block) = self.panic_block.take() {
            self.last_call = Some(LastCall {
                local,
                given: Given::Panicked(block),
            });
        }
        Ok(())
    }

    fn leave(&mut self, local: LocalId) -> Made<()> {
        let value = self.get(local)?;
        match self.function.convention {
            Convention::Code | Convention::Member(_) | Convention::Entry => {
                let zero = self.builder.ins().iconst(I64, 0);
                self.builder.ins().return_(&[value, zero])
            }
        };
        Ok(())
    }

    /// `panic message`: the runtime library ends the program, or, inside `catch_panic`, gives back
    /// the message, which the function gives back with the signal `PANICKED`. The statement took
    /// over the message, which the runtime library borrowed.
    fn panic(&mut self, message: LocalId) -> Made<()> {
        let borrowed = self.get(message)?;
        let given = self.runtime(RuntimeFunction::Panic, &[borrowed])?;
        self.drop_local(message)?;
        let signal = self.builder.ins().iconst(I64, PANICKED.cast_signed());
        self.builder.ins().return_(&[given, signal]);
        Ok(())
    }

    /// Goes to the block of the panics of the value that is translated, with the message. The
    /// caller goes on in another block.
    pub(crate) fn panicked(&mut self, message: Value) {
        let target = if let Some(block) = self.panic_block {
            block
        } else {
            let block = self.new_block();
            self.builder.append_block_param(block, I64);
            self.builder.set_cold_block(block);
            self.unchecked.push(block);
            self.panic_block = Some(block);
            block
        };
        self.builder.ins().jump(target, &[message.into()]);
    }

    /// Goes on in a block that every jump to it is written for already. Cranelift then knows at once
    /// where the values of the variables come from, and need not look again for each block at the
    /// end, which takes long in a function with many blocks.
    pub(crate) fn enter(&mut self, block: Block) {
        self.builder.switch_to_block(block);
        self.builder.seal_block(block);
    }

    pub(super) fn new_block(&mut self) -> Block {
        self.builder.create_block()
    }

    /// The address of a place in the image.
    pub(crate) fn address(&mut self, symbol: Symbol) -> Value {
        let name = self
            .builder
            .func
            .declare_imported_user_function(symbol.name());
        let global = self
            .builder
            .func
            .create_global_value(GlobalValueData::Symbol {
                name: ExternalName::user(name),
                offset: 0.into(),
                colocated: true,
                tls: false,
            });
        self.builder.ins().symbol_value(I64, global)
    }

    /// The address of the word of a value outside of functions.
    fn global_place(&mut self, global: u32) -> Value {
        let base = self.address(Symbol::Globals);
        let offset = i64::from(global) * 8;
        self.builder.ins().iadd_imm(base, offset)
    }

    /// A function of the program, to call directly.
    pub(crate) fn callee(&mut self, function: asterion_mir::FunctionId) -> Made<FuncRef> {
        let position = usize::try_from(function.0).map_err(|_| Problem::TooLarge)?;
        let called = self.program.functions.get(position);
        let called = called.ok_or(Problem::Broken("a call of a function that does not exist"))?;
        let signature = signature(called.parameters.len(), RESULTS);
        let signature = self.builder.import_signature(signature);
        let name = self
            .builder
            .func
            .declare_imported_user_function(Symbol::Function(function).name());
        Ok(self.builder.import_function(ExtFuncData {
            name: ExternalName::user(name),
            signature,
            colocated: true,
            patchable: false,
        }))
    }
}

/// Memory accesses that never fail and are aligned.
pub(crate) fn trusted() -> MemFlags {
    MemFlags::trusted()
}
