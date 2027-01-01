//! Puts the code of a function in the place of a call.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_mir::change;
use asterion_mir::ends::Panics;
use asterion_mir::{
    Block, Class, Function, FunctionId, Local, LocalId, SiteId, Statement, Static, StaticId,
    TypeBit, Value,
};

use crate::fresh::{self, Into, Names};
use crate::inline::bodies::{Bodies, Body, SMALL};
use crate::inline::checks::{self, PassedOn};
use crate::inline::ends::{Ends, Stop};
use crate::inline::known::Known;
use crate::loops::wanted::{HandedOn, Wanted};
use crate::passes::simpler;
use crate::sites::Added;

/// How many statements a function can have that gets others.
const LARGE: usize = 4000;

/// What all functions share while the code of others comes to them.
pub(crate) struct Inliner<'program> {
    pub(crate) bodies: Bodies<'program>,
    pub(crate) sites: Added<'program>,
    pub(crate) statics: &'program [Static],
    /// What a panic can end.
    pub(crate) panics: Panics,
    /// The functions that variables of loops hold: these come also if they are larger than others.
    pub(crate) steps: BTreeSet<FunctionId>,
}

impl Inliner<'_> {
    /// Changes a function, and says whether it did.
    pub(crate) fn inline(&mut self, function: &mut Function) -> bool {
        self.inline_some(function, None).0
    }

    /// The same, but if some are wanted, only these come. Gives back what they came for as well.
    pub(crate) fn inline_some(
        &mut self,
        function: &mut Function,
        wanted: Option<&Wanted>,
    ) -> (bool, Vec<HandedOn>) {
        let mut next_label = fresh::next_label(function);
        let body = mem::take(&mut function.body);
        let mut known = BTreeMap::new();
        self.known_in(&body, &mut known);
        let mut caller = Caller {
            size: fresh::size(&body.0, LARGE),
            locals: &mut function.locals,
            next_label: &mut next_label,
            known,
            inliner: self,
            wanted,
            handed_on: Vec::new(),
            has_changed: false,
        };
        function.body = caller.block(body);
        (caller.has_changed, caller.handed_on)
    }
}

struct Caller<'function, 'program> {
    size: usize,
    locals: &'function mut Vec<Local>,
    next_label: &'function mut u32,
    known: BTreeMap<LocalId, Known>,
    inliner: &'function mut Inliner<'program>,
    /// The arrays for which functions come, if no others do.
    wanted: Option<&'function Wanted>,
    /// The arrays of the functions that came for one.
    handed_on: Vec<HandedOn>,
    has_changed: bool,
}

/// A call that the code of its function comes to.
struct Call {
    result: LocalId,
    function: FunctionId,
    names: Names,
    /// The parameters that stand for something fixed in the program.
    fixed: Vec<(LocalId, StaticId)>,
}

/// The `Stopped` after a call.
struct After {
    value: LocalId,
    signal: LocalId,
    then: Block,
    passed_on: PassedOn,
}

impl Caller<'_, '_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output = Vec::new();
        let mut left = statements.into_iter().peekable();
        while let Some(mut statement) = left.next() {
            if let Statement::Let(local, Value::Call(function, arguments, _)) = &statement
                && let Some(call) = self.call(*local, *function, arguments)
            {
                let after = left.next_if(|next| matches!(next, Statement::Stopped { .. }));
                let after = after.and_then(|after| self.after(after));
                self.put(call, after, &mut output);
                continue;
            }
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            output.push(statement);
        }
        Block(output)
    }

    /// The check after a call, unless it passes on everything.
    fn after(&mut self, statement: Statement) -> Option<After> {
        let is_token = |local| matches!(self.known.get(&local), Some(Known::Token));
        let passed_on = checks::passed_on(&statement, &is_token);
        if passed_on == PassedOn::Everything {
            return None;
        }
        let Statement::Stopped {
            value,
            signal,
            then,
        } = statement
        else {
            return None;
        };
        Some(After {
            value,
            signal,
            then: self.block(then),
            passed_on,
        })
    }

    /// The names of a function in the place of a call. `None` if the call stays.
    fn call(
        &mut self,
        result: LocalId,
        function: FunctionId,
        arguments: &[LocalId],
    ) -> Option<Call> {
        let body = self.inliner.bodies.get(function)?;
        let cause = self
            .wanted
            .and_then(|wanted| wanted.cause(body.fills, result, arguments));
        if self.wanted.is_some() && cause.is_none() {
            return None;
        }
        let is_step = self.inliner.steps.contains(&function);
        let is_known = self.gets_something_known(function, arguments);
        let is_loop_with = body.loops > 0 && is_known;
        let blocked = (body.is_large && !is_step && !is_loop_with)
            || (body.loops > 0 && !is_step && !is_known);
        if self.size > LARGE
            || blocked && cause.is_none()
            || body.parameters.len() != arguments.len()
        {
            return None;
        }
        let fills = body.fills;
        let mut names = Names::default();
        for (parameter, argument) in body.parameters.iter().zip(arguments) {
            names.call(*parameter, *argument);
        }
        let fixed = self.fixed(body, &names, arguments)?;
        let outer = site_of(self.locals, result);
        let first = self.locals.len();
        for (id, local) in (0..).map(LocalId).zip(&body.locals) {
            let is_fixed = fixed.iter().any(|(parameter, _)| *parameter == id);
            if is_fixed || !body.parameters.contains(&id) {
                names.call(id, LocalId(u32::try_from(self.locals.len()).ok()?));
                self.locals.push(Local {
                    site: self.inliner.sites.copied(local.site, outer),
                    ..local.clone()
                });
            }
        }
        for at in first..self.locals.len() {
            let class = self
                .locals
                .get(at)
                .map(|local| self.class(&names, local.class));
            if let Some((local, class)) = self.locals.get_mut(at).zip(class) {
                local.class = class;
            }
        }
        if let Some((wanted, cause)) = self.wanted.zip(cause) {
            let fills = fills.map(|fills| names.local(fills));
            self.handed_on.push(wanted.handed_on(cause, result, fills));
        }
        Some(Call {
            result,
            function,
            names,
            fixed,
        })
    }

    /// The parameters that need a local of their own: they count what they hold, and the argument is something fixed in
    /// the program in a local without counts, as the key of an effect. That is never counted, so it fits both. `None` if
    /// a parameter and its argument do not fit otherwise.
    fn fixed(
        &self,
        body: &Body,
        names: &Names,
        arguments: &[LocalId],
    ) -> Option<Vec<(LocalId, StaticId)>> {
        let mut fixed = Vec::new();
        let arguments = body.parameters.iter().zip(arguments);
        for ((parameter, argument), is_handed_over) in arguments.zip(&body.handed_over) {
            let own = self.class(names, class_of(&body.locals, *parameter)?);
            let given = class_of(self.locals, *argument)?;
            // The handlers of a function are in a local without counts, because its caller keeps them.
            let is_lent = own == Class::Number && given.is_counted() && !is_handed_over;
            if own == given || is_lent {
                continue;
            }
            let Some(Known::Fixed(object) | Known::Plain(object)) = self.known.get(argument) else {
                return None;
            };
            if own != Class::Object || given != Class::Number {
                return None;
            }
            fixed.push((*parameter, *object));
        }
        Some(fixed)
    }

    /// Whether one of the arguments of a call is an object that this function made, but for the closure whose code
    /// is called.
    fn gets_something_known(&self, function: FunctionId, arguments: &[LocalId]) -> bool {
        arguments
            .iter()
            .any(|argument| match self.known.get(argument) {
                Some(Known::Code(code)) => *code != function,
                Some(Known::Object | Known::Fixed(_)) => true,
                Some(Known::Bits(_) | Known::Number(_) | Known::Plain(_) | Known::Token) | None => {
                    false
                }
            })
    }

    /// The class of a local of the code in this function.
    fn class(&self, names: &Names, class: Class) -> Class {
        let class = names.class(class);
        let Class::Unknown { types, bit } = class else {
            return class;
        };
        let known = match self.known.get(&types) {
            Some(Known::Bits(bits)) => usize::try_from(bit)
                .ok()
                .and_then(|bit| bits.get(bit))
                .copied(),
            Some(Known::Number(word)) => Some(simpler::written_bit(*word, bit)),
            Some(
                Known::Code(_) | Known::Object | Known::Fixed(_) | Known::Plain(_) | Known::Token,
            )
            | None => None,
        };
        match known {
            Some(TypeBit::Number) => Class::Number,
            Some(TypeBit::Object | TypeBit::Closing | TypeBit::Nullable) => Class::Object,
            Some(TypeBit::From { types, bit }) => Class::Unknown { types, bit },
            None => class,
        }
    }

    /// Puts the code of a function in the place of a call.
    fn put(&mut self, call: Call, after: Option<After>, output: &mut Vec<Statement>) {
        let Call {
            result,
            function,
            mut names,
            fixed,
        } = call;
        let Some(body) = self.inliner.bodies.get(function) else {
            return;
        };
        self.has_changed = true;
        self.size += fresh::size(&body.code.0, SMALL);
        let mut into = Into {
            locals: self.locals,
            next_label: self.next_label,
        };
        let exit = into.label();
        let stop = after.as_ref().map(|after| Stop {
            value: after.value,
            signal: after.signal,
            label: into.label(),
            passed_on: after.passed_on,
        });
        let mut ends = Ends { result, exit, stop };
        let mut code = names.block(&body.code, &mut into);
        let outer = site_of(into.locals, result);
        self.inliner.sites.of_panics(&mut code, outer);
        let is_checked = self.inliner.panics == Panics::EndRequest;
        let code = ends.lead(code, is_checked.then_some(&mut into));
        for (parameter, object) in fixed {
            output.push(Statement::Let(
                names.local(parameter),
                Value::Static(object),
            ));
        }
        output.push(Statement::Declare(result));
        let code = match after {
            None => code,
            Some(After {
                value,
                signal,
                then,
                ..
            }) => {
                output.extend([Statement::Declare(value), Statement::Declare(signal)]);
                let label = stop.map_or(exit, |stop| stop.label);
                let mut statements = vec![Statement::Labeled(label, code)];
                statements.extend(then.0);
                Block(statements)
            }
        };
        output.push(Statement::Labeled(exit, code));
    }
}

fn class_of(locals: &[Local], LocalId(local): LocalId) -> Option<Class> {
    locals
        .get(usize::try_from(local).ok()?)
        .map(|local| local.class)
}

pub(super) fn site_of(locals: &[Local], LocalId(local): LocalId) -> Option<SiteId> {
    locals.get(usize::try_from(local).ok()?)?.site
}
