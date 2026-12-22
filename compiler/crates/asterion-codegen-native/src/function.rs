//! Translates one MIR function to Cranelift: its statements and control flow.

use asterion_abi::{PANICKED, RuntimeFunction};
use asterion_mir::ownership;
use asterion_mir::{Block as MirBlock, Convention, Function, LabelId, LocalId, Program, Statement};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{
    AbiParam, Block, ExtFuncData, ExternalName, FuncRef, GlobalValueData, InstBuilder, MemFlags,
    Signature, TrapCode, Value,
};
use cranelift_codegen::isa::CallConv;
use cranelift_frontend::{FunctionBuilder, Variable};
use std::mem;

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

/// The translation of one function.
pub(crate) struct Translator<'program, 'builder> {
    /// The whole program.
    pub(crate) program: &'program Program,
    /// The function.
    pub(crate) function: &'program Function,
    /// Where the code goes.
    pub(crate) builder: FunctionBuilder<'builder>,
    /// The variable of each local.
    variables: Vec<Variable>,
    /// The labels around the current statement: where `Continue` and `Break` go.
    labels: Vec<(LabelId, Block, Block)>,
    /// The call just before, for `Stopped`.
    pub(crate) last_call: Option<LastCall>,
    /// While a value is translated: the block that its panics go to, with the message.
    pub(crate) panic_block: Option<Block>,
    /// The blocks of panics that no `Stopped` took yet, which end in a trap if none does.
    unchecked: Vec<Block>,
    /// Whether the code being translated is rarely run: the code after a stop signal, and a
    /// block that ends in a panic or leaves the function. There each change of a count is one
    /// call of the runtime library, not the code of the fast case inline.
    pub(crate) cold: bool,
    /// What checks of the function cannot fail, from local facts.
    pub(crate) safety: facts::Safety,
    /// The local whose value is being translated, for its safety entry.
    pub(crate) current: Option<LocalId>,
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
    ) -> Self {
        let variables = function
            .locals
            .iter()
            .map(|_| builder.declare_var(I64))
            .collect();
        Translator {
            program,
            function,
            builder,
            variables,
            labels: Vec::new(),
            last_call: None,
            panic_block: None,
            unchecked: Vec::new(),
            cold: false,
            safety: facts::analyze(function),
            current: None,
        }
    }

    /// Translates the whole function.
    pub(crate) fn translate(mut self) -> Made<()> {
        let entry = self.builder.create_block();
        self.builder.append_block_params_for_function_params(entry);
        self.builder.switch_to_block(entry);
        let parameters = self.builder.block_params(entry).to_vec();
        let zero = self.builder.ins().iconst(I64, 0);
        for variable in self.variables.clone() {
            self.builder.def_var(variable, zero);
        }
        for (local, value) in self.function.parameters.iter().zip(parameters) {
            self.set(*local, value)?;
        }
        self.block(&self.function.body)?;
        if !self.is_ended() {
            self.builder.ins().trap(UNREACHABLE);
        }
        for unchecked in mem::take(&mut self.unchecked) {
            self.builder.switch_to_block(unchecked);
            self.builder.ins().trap(UNREACHABLE);
        }
        self.builder.seal_all_blocks();
        self.builder.finalize();
        Ok(())
    }

    /// The value of a local.
    pub(crate) fn get(&mut self, local: LocalId) -> Made<Value> {
        let variable = self.variable(local)?;
        Ok(self.builder.use_var(variable))
    }

    /// Gives a local a value.
    pub(crate) fn set(&mut self, local: LocalId, value: Value) -> Made<()> {
        let variable = self.variable(local)?;
        self.builder.def_var(variable, value);
        Ok(())
    }

    fn variable(&self, LocalId(local): LocalId) -> Made<Variable> {
        let position = usize::try_from(local).map_err(|_| Problem::Broken("a local"))?;
        let found = self.variables.get(position).copied();
        found.ok_or(Problem::Broken("a local that does not exist"))
    }

    /// Whether the current block has ended, so that code after it is never reached.
    fn is_ended(&self) -> bool {
        let Some(block) = self.builder.current_block() else {
            return true;
        };
        let last = self.builder.func.layout.last_inst(block);
        last.is_some_and(|inst| self.builder.func.dfg.insts[inst].opcode().is_terminator())
    }

    /// Continues in a new block that nothing jumps to, after code that ended its block.
    fn after_end(&mut self) {
        let next = self.builder.create_block();
        self.builder.switch_to_block(next);
    }

    fn block(&mut self, MirBlock(statements): &MirBlock) -> Made<()> {
        let outside = self.cold;
        let rare = values::rare_from(statements);
        for (position, statement) in statements.iter().enumerate() {
            if self.is_ended() {
                self.after_end();
            }
            self.cold = outside || rare.is_some_and(|first| position >= first);
            let location = self.builder.srcloc();
            self.statement(statement)?;
            if !matches!(statement, Statement::Let(..)) {
                // The code after a branch or a loop does not belong to the last code inside of it.
                self.builder.set_srcloc(location);
            }
        }
        self.cold = outside;
        Ok(())
    }

    /// Translates the code of an arm that starts in `start`, and marks `start` as cold for
    /// Cranelift if the arm ends in a panic or leaves the function.
    fn arm(&mut self, start: Block, code: &MirBlock) -> Made<()> {
        if values::rare_from(&code.0) == Some(0) {
            self.builder.set_cold_block(start);
        }
        self.builder.switch_to_block(start);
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
            Statement::Panic(message) => self.panic(*message),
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
        self.builder.set_srcloc(location);
        let result = self.value(local, value);
        self.builder.set_srcloc(locations::after(location));
        self.current = None;
        let value = result?;
        if let Some(block) = self.panic_block.take() {
            self.last_call = Some(LastCall {
                local,
                given: Given::Panicked(block),
            });
        }
        self.set(local, value)
    }

    fn leave(&mut self, local: LocalId) -> Made<()> {
        let value = self.get(local)?;
        match self.function.convention {
            Convention::Code | Convention::Entry => {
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

    /// Runs `then` if the value just before gave a stop signal.
    fn stopped(&mut self, value: LocalId, signal: LocalId, then: &MirBlock) -> Made<()> {
        let Some(last) = self.last_call.take() else {
            return Ok(());
        };
        let LastCall { local: call, given } = last;
        let after = self.new_block();
        let (given, stop) = match given {
            Given::Pair { value, signal } => {
                let stopping = self.new_block();
                self.builder.ins().brif(signal, stopping, &[], after, &[]);
                self.builder.set_cold_block(stopping);
                self.builder.switch_to_block(stopping);
                (value, signal)
            }
            Given::Panicked(stopping) => {
                self.builder.ins().jump(after, &[]);
                self.unchecked.retain(|block| *block != stopping);
                self.builder.switch_to_block(stopping);
                let message = self.builder.block_params(stopping).first().copied();
                let message = message.ok_or(Problem::Broken("a panic without its message"))?;
                let signal = self.builder.ins().iconst(I64, PANICKED.cast_signed());
                (message, signal)
            }
        };
        let zero = self.builder.ins().iconst(I64, 0);
        self.set(call, zero)?;
        self.set(value, given)?;
        self.set(signal, stop)?;
        let outside = mem::replace(&mut self.cold, true);
        self.block(then)?;
        self.cold = outside;
        if !self.is_ended() {
            self.builder.ins().jump(after, &[]);
        }
        self.builder.switch_to_block(after);
        Ok(())
    }

    fn branch(&mut self, condition: LocalId, then: &MirBlock, otherwise: &MirBlock) -> Made<()> {
        match self.safety.of(condition).known() {
            Some(facts::Truth::Holds) => return self.block(then),
            Some(facts::Truth::Fails) => return self.block(otherwise),
            None => {}
        }
        let condition = self.get(condition)?;
        let (yes, no, after) = (self.new_block(), self.new_block(), self.new_block());
        self.builder.ins().brif(condition, yes, &[], no, &[]);
        for (start, code) in [(yes, then), (no, otherwise)] {
            self.arm(start, code)?;
            if !self.is_ended() {
                self.builder.ins().jump(after, &[]);
            }
        }
        self.builder.switch_to_block(after);
        Ok(())
    }

    fn switch(&mut self, value: LocalId, cases: &[MirBlock]) -> Made<()> {
        let value = self.get(value)?;
        let after = self.new_block();
        let starts: Vec<Block> = cases.iter().map(|_| self.new_block()).collect();
        let Some((last, others)) = starts.split_last() else {
            return Err(Problem::Broken("a switch without cases"));
        };
        let mut switch = cranelift_frontend::Switch::new();
        for (position, start) in others.iter().enumerate() {
            let position = u128::try_from(position).map_err(|_| Problem::TooLarge)?;
            switch.set_entry(position, *start);
        }
        switch.emit(&mut self.builder, value, *last);
        for (start, code) in starts.iter().zip(cases) {
            self.arm(*start, code)?;
            if !self.is_ended() {
                self.builder.ins().jump(after, &[]);
            }
        }
        self.builder.switch_to_block(after);
        Ok(())
    }

    fn repeat(&mut self, label: LabelId, body: &MirBlock) -> Made<()> {
        let (header, after) = (self.new_block(), self.new_block());
        self.builder.ins().jump(header, &[]);
        self.builder.switch_to_block(header);
        self.labels.push((label, header, after));
        let outside = mem::replace(&mut self.cold, false);
        self.block(body)?;
        self.cold = outside;
        self.labels.pop();
        if !self.is_ended() {
            self.builder.ins().jump(header, &[]);
        }
        self.builder.switch_to_block(after);
        Ok(())
    }

    fn labeled(&mut self, label: LabelId, body: &MirBlock) -> Made<()> {
        let after = self.new_block();
        self.labels.push((label, after, after));
        self.block(body)?;
        self.labels.pop();
        if !self.is_ended() {
            self.builder.ins().jump(after, &[]);
        }
        self.builder.switch_to_block(after);
        Ok(())
    }

    fn jump_to(&mut self, label: LabelId, jump: Jump) -> Made<()> {
        let found = self.labels.iter().rev().find(|(other, ..)| *other == label);
        let (_, header, after) = found.ok_or(Problem::Broken("a label that is not around"))?;
        let target = match jump {
            Jump::Continue => *header,
            Jump::Break => *after,
        };
        self.builder.ins().jump(target, &[]);
        Ok(())
    }

    fn new_block(&mut self) -> Block {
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

/// Where a jump to a label goes.
#[derive(Clone, Copy)]
enum Jump {
    /// To the start of the loop.
    Continue,
    /// To the code after it.
    Break,
}
