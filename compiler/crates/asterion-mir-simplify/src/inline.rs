//! Puts the code of small functions in the place of their calls (ARC-11), so that the other passes see both sides
//! at once: who makes a value and who opens it, who performs an operation and who handles it.
//!
//! `return` becomes the end of a block with a label. A function that can be stopped leaves its code with a stop
//! signal; in the place of a call, that is a way to the code of the `Stopped` after the call (ARC-26).
//!
//! A function with a loop comes only if it gets a function, a handler, or another object that is known at the call: then
//! each round gets simpler. Otherwise its loop would only share the registers with all of the code around the call.

use std::collections::BTreeMap;
use std::mem;

use asterion_abi::RuntimeFunction;
use asterion_mir::blocks;
use asterion_mir::change;
use asterion_mir::ends::Panics;
use asterion_mir::ownership;
use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, Holds, LabelId, Local, LocalId, SiteId,
    Statement, Static, StaticField, StaticId, TypeBit, Value,
};

use crate::fresh::{self, Into, Names};
use crate::loops::wanted::{self, HandedOn, Wanted};
use crate::passes::simpler;
use crate::sites::Added;
use crate::uses::Uses;

/// How many statements a function can have to come to each of its calls.
const SMALL: usize = 48;

/// How many statements a function can have that gets others.
const LARGE: usize = 4000;

/// A function that can come to the place of its calls.
pub(crate) struct Body {
    parameters: Vec<LocalId>,
    locals: Vec<Local>,
    code: Block,
    /// For each parameter, whether the code hands it over.
    handed_over: Vec<bool>,
    pub(crate) loops: usize,
    /// The variable with the array that it fills in a loop and gives back.
    pub(crate) fills: Option<LocalId>,
}

/// The functions whose code can come to a call.
pub(crate) struct Bodies<'program> {
    /// Those of the other groups.
    pub(crate) others: &'program dyn Fn(FunctionId) -> Option<&'program Body>,
    /// Those that are done in the same group.
    pub(crate) own: BTreeMap<FunctionId, Body>,
}

impl Bodies<'_> {
    pub(crate) fn get(&self, id: FunctionId) -> Option<&Body> {
        self.own.get(&id).or_else(|| (self.others)(id))
    }
}

/// What a function is for its callers, if its code can come to them.
pub(crate) fn body_of(function: &Function, id: FunctionId) -> Option<Body> {
    let Block(statements) = &function.body;
    if function.convention == Convention::Entry || fresh::size(statements, SMALL) > SMALL {
        return None;
    }
    let mut loops = 0;
    let mut left: Vec<&Statement> = statements.iter().collect();
    while let Some(statement) = left.pop() {
        loops += usize::from(matches!(statement, Statement::Loop(..)));
        if !can_move(statement, id) {
            return None;
        }
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    let uses = Uses::of(function);
    let parameters = function.parameters.iter();
    Some(Body {
        parameters: function.parameters.clone(),
        locals: function.locals.clone(),
        code: function.body.clone(),
        handed_over: parameters
            .map(|parameter| uses.of_local(*parameter).is_handed_over)
            .collect(),
        loops,
        fills: if loops > 0 {
            wanted::given_back(function)
        } else {
            None
        },
    })
}

/// Whether a statement means the same in another function.
fn can_move(statement: &Statement, id: FunctionId) -> bool {
    if let Statement::Let(_, Value::Runtime(function, _)) = statement {
        // The turn of a clause goes back at every end of its function (`panics.rs` of `asterion-mir-counts`).
        let turns = [RuntimeFunction::TurnTake, RuntimeFunction::TurnGive];
        return !turns.contains(function);
    }
    if let Statement::Let(_, Value::Call(function, _, _)) = statement {
        return *function != id;
    }
    !matches!(statement, Statement::SetGlobal(..))
}

/// What all functions share while the code of others comes to them.
pub(crate) struct Inliner<'program> {
    pub(crate) bodies: Bodies<'program>,
    pub(crate) sites: Added<'program>,
    pub(crate) statics: &'program [Static],
    /// What a panic can end.
    pub(crate) panics: Panics,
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

/// What is known of a local before the code of others comes.
enum Known {
    /// A word that says which types hold objects.
    Bits(Vec<TypeBit>),
    Number(u64),
    /// A closure of a function.
    Code(FunctionId),
    /// Another object with fields.
    Object,
}

impl Inliner<'_> {
    fn known_in(&self, Block(statements): &Block, found: &mut BTreeMap<LocalId, Known>) {
        for statement in statements {
            if let Statement::Let(local, value) = statement
                && let Some(known) = self.known(value)
            {
                found.insert(*local, known);
            }
            for inner in blocks::inner_blocks(statement) {
                self.known_in(inner, found);
            }
        }
    }

    fn known(&self, value: &Value) -> Option<Known> {
        if let Value::Types(bits) = value {
            return Some(Known::Bits(bits.clone()));
        }
        if let Value::Number(word) = value {
            return Some(Known::Number(*word));
        }
        if let Value::Closure(function, _) = value {
            return Some(Known::Code(*function));
        }
        let Value::Static(StaticId(id)) = value else {
            return matches!(value, Value::New { .. }).then_some(Known::Object);
        };
        let object = usize::try_from(*id).ok();
        let Static::Object { fields, .. } = object.and_then(|id| self.statics.get(id))? else {
            return None;
        };
        match fields.first()? {
            StaticField::Code(function) => Some(Known::Code(*function)),
            StaticField::Static(_) | StaticField::Number(_) => Some(Known::Object),
        }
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
}

/// The `Stopped` after a call.
struct After {
    value: LocalId,
    signal: LocalId,
    then: Block,
}

/// Where the ends of the code go.
#[derive(Clone, Copy)]
struct Ends {
    result: LocalId,
    exit: LabelId,
    stop: Option<Stop>,
}

#[derive(Clone, Copy)]
struct Stop {
    value: LocalId,
    signal: LocalId,
    label: LabelId,
}

impl Caller<'_, '_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output = Vec::new();
        let mut left = statements.into_iter().peekable();
        while let Some(mut statement) = left.next() {
            if let Statement::Let(local, Value::Call(function, arguments, _)) = &statement
                && let Some(names) = self.names(*local, *function, arguments)
            {
                let call = Call {
                    result: *local,
                    function: *function,
                    names,
                };
                let after = left.next_if(|next| matches!(next, Statement::Stopped { .. }));
                let after = after.filter(|after| !only_passes_on(after));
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

    fn after(&mut self, statement: Statement) -> Option<After> {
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
        })
    }

    /// The names of the locals of a function in the place of a call. `None` if the call stays.
    fn names(
        &mut self,
        result: LocalId,
        function: FunctionId,
        arguments: &[LocalId],
    ) -> Option<Names> {
        let body = self.inliner.bodies.get(function)?;
        let cause = self
            .wanted
            .and_then(|wanted| wanted.cause(body.fills, result, arguments));
        if self.wanted.is_some() && cause.is_none() {
            return None;
        }
        if self.size > LARGE
            || body.parameters.len() != arguments.len()
            || body.loops > 0 && cause.is_none() && !self.gets_something_known(function, arguments)
        {
            return None;
        }
        let fills = body.fills;
        let mut names = Names::default();
        for (parameter, argument) in body.parameters.iter().zip(arguments) {
            names.call(*parameter, *argument);
        }
        let arguments = body.parameters.iter().zip(arguments).zip(&body.handed_over);
        for ((parameter, argument), is_handed_over) in arguments {
            let own = self.class(&names, class_of(&body.locals, *parameter)?);
            let given = class_of(self.locals, *argument)?;
            // The handlers of a function are in a local without counts, because its caller keeps them.
            let is_lent = own == Class::Number && given.is_counted() && !is_handed_over;
            if own != given && !is_lent {
                return None;
            }
        }
        let outer = site_of(self.locals, result);
        let first = self.locals.len();
        for (id, local) in (0..).map(LocalId).zip(&body.locals) {
            if !body.parameters.contains(&id) {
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
        Some(names)
    }

    /// Whether one of the arguments of a call is an object that this function made, but for the closure whose code
    /// is called.
    fn gets_something_known(&self, function: FunctionId, arguments: &[LocalId]) -> bool {
        arguments
            .iter()
            .any(|argument| match self.known.get(argument) {
                Some(Known::Code(code)) => *code != function,
                Some(Known::Object) => true,
                Some(Known::Bits(_) | Known::Number(_)) | None => false,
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
            Some(Known::Code(_) | Known::Object) | None => None,
        };
        match known {
            Some(TypeBit::Number) => Class::Number,
            Some(TypeBit::Object | TypeBit::Closing) => Class::Object,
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
        });
        let mut ends = Ends { result, exit, stop };
        let mut code = names.block(&body.code, &mut into);
        let outer = site_of(into.locals, result);
        self.inliner.sites.of_panics(&mut code, outer);
        let is_checked = self.inliner.panics == Panics::EndRequest;
        let code = ends.lead(code, is_checked.then_some(&mut into));
        output.push(Statement::Declare(result));
        let code = match after {
            None => code,
            Some(After {
                value,
                signal,
                then,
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

impl Ends {
    /// The code whose ends lead to where the call would. With `checks`, each value that can panic is checked, as
    /// the `Stopped` after the call checked the whole call.
    fn lead(&mut self, Block(statements): Block, mut checks: Option<&mut Into<'_>>) -> Block {
        let mut output = Vec::new();
        let unchecked: Vec<bool> = (0..statements.len())
            .map(|position| ownership::is_unchecked(&statements, position))
            .collect();
        for (mut statement, is_unchecked) in statements.into_iter().zip(unchecked) {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.lead(mem::take(inner), checks.as_deref_mut());
            }
            match (&statement, self.stop) {
                (Statement::Return(value), _) => {
                    output.push(Statement::Set(self.result, *value));
                    output.push(Statement::Break(self.exit));
                }
                (Statement::Unwind { value, signal }, Some(stop)) => {
                    output.extend(stop.with(*value, *signal));
                }
                (Statement::Let(..), Some(stop)) if is_unchecked => {
                    output.push(statement);
                    if let Some(into) = checks.as_deref_mut() {
                        output.extend(stop.check(into));
                    }
                }
                (Statement::Panic(message, site), Some(stop)) => {
                    if !is_raised(&output)
                        && let Some(into) = checks.as_deref_mut()
                    {
                        output.extend(stop.raise(*message, *site, into).into_iter().flatten());
                    }
                    // It says that the code goes no further.
                    output.push(statement);
                }
                _ => output.push(statement),
            }
        }
        Block(output)
    }
}

impl Stop {
    fn with(self, value: LocalId, signal: LocalId) -> [Statement; 3] {
        [
            Statement::Set(self.value, value),
            Statement::Set(self.signal, signal),
            Statement::Break(self.label),
        ]
    }

    /// A panic that leads to where the call would, as the lowering writes one with deferred code around it. The code after
    /// the check runs that.
    fn raise(
        self,
        message: LocalId,
        site: Option<SiteId>,
        into: &mut Into<'_>,
    ) -> Option<[Statement; 2]> {
        let raised = into.local(Local {
            name: "raised".to_owned(),
            class: Class::Number,
            site: site.or_else(|| site_of(into.locals, message)),
            holds: Holds::Value,
        })?;
        let panic = Value::Runtime(RuntimeFunction::Panic, vec![message]);
        Some([Statement::Let(raised, panic), self.check(into)?])
    }

    fn check(self, into: &mut Into<'_>) -> Option<Statement> {
        let mut number = |name: &str| {
            into.local(Local {
                name: name.to_owned(),
                class: Class::Number,
                site: None,
                holds: Holds::Value,
            })
        };
        let (value, signal) = (number("stopped")?, number("signal")?);
        Some(Statement::Stopped {
            value,
            signal,
            then: Block(self.with(value, signal).into()),
        })
    }
}

/// Whether a check only passes the stop on to the caller of this function. Then what stops in the code of the call can do
/// that itself, and needs no way to the check.
fn only_passes_on(check: &Statement) -> bool {
    let Statement::Stopped {
        value,
        signal,
        then: Block(then),
    } = check
    else {
        return false;
    };
    let passed = Statement::Unwind {
        value: *value,
        signal: *signal,
    };
    then.as_slice() == [passed]
}

/// Whether the last statements are a panic that leads somewhere.
fn is_raised(statements: &[Statement]) -> bool {
    matches!(
        statements,
        [
            ..,
            Statement::Let(_, Value::Runtime(RuntimeFunction::Panic, _)),
            Statement::Stopped { .. },
        ]
    )
}

fn class_of(locals: &[Local], LocalId(local): LocalId) -> Option<Class> {
    locals
        .get(usize::try_from(local).ok()?)
        .map(|local| local.class)
}

fn site_of(locals: &[Local], LocalId(local): LocalId) -> Option<SiteId> {
    locals.get(usize::try_from(local).ok()?)?.site
}
