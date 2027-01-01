//! The printed form of MIR, for people: `ASTERION_DEBUG_MIR=1` shows it, the tests of the reference
//! counts compare it, and the messages of the check name the statements by their numbers in it.
//!
//! Every statement gets a number, in the order in which it is written, counting the statements
//! inside of `if`, `switch`, `loop`, and blocks as well. The number is at the start of its line.

use std::fmt::{self, Display, Formatter};

use asterion_abi::Kind;

use crate::blocks;
use crate::calculations;
use crate::tree::{
    Block, Class, Convention, EffectId, Function, Holds, Local, LocalId, MemberId, Program,
    Statement, Static, StaticField,
};
use crate::values::Taken;
use crate::values::{TypeBit, Value};

impl Display for Program {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        for (position, value) in self.statics.iter().enumerate() {
            writeln!(formatter, "s{position} = {}", Printed(value))?;
        }
        for (position, effect) in self.effects.iter().enumerate() {
            writeln!(formatter, "e{position} = {}", effect.key)?;
        }
        for (position, member) in self.members.iter().enumerate() {
            let handlers = member
                .handlers
                .iter()
                .map(|EffectId(effect)| format!("e{effect}"));
            let handlers: Vec<String> = handlers.collect();
            writeln!(
                formatter,
                "m{position} = {}({})",
                member.name,
                handlers.join(", ")
            )?;
        }
        if let Some(start) = self.start {
            writeln!(formatter, "start: f{}", start.0)?;
        }
        if let Some(main) = self.main {
            writeln!(formatter, "main: f{}", main.0)?;
        }
        for test in &self.tests {
            writeln!(
                formatter,
                "test: f{} (s{}, s{})",
                test.function.0, test.module.0, test.name.0
            )?;
        }
        for (position, function) in self.functions.iter().enumerate() {
            writeln!(formatter)?;
            write!(formatter, "f{position} {function}")?;
        }
        Ok(())
    }
}

impl Display for Function {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let called = match self.convention {
            Convention::Code => String::new(),
            Convention::Member(MemberId(member)) => format!(" for m{member}"),
            Convention::Entry => " entry".to_owned(),
        };
        writeln!(
            formatter,
            "{}({}){called}",
            self.name,
            arguments(&self.parameters, self.taken)
        )?;
        let locals = self.locals.iter().enumerate();
        let locals: Vec<String> = locals
            .map(|(position, local)| described(position, local))
            .collect();
        writeln!(formatter, "  locals: {}", locals.join(", "))?;
        let mut printer = Printer {
            formatter,
            next: 0,
            width: digits(blocks::statements_in(&self.body)),
        };
        printer.block(&self.body, 1)
    }
}

/// Writes the statements of a function with their numbers.
struct Printer<'formatter, 'output> {
    formatter: &'formatter mut Formatter<'output>,
    /// The number of the next statement.
    next: u32,
    /// How many digits the numbers have.
    width: usize,
}

impl Printer<'_, '_> {
    fn block(&mut self, Block(statements): &Block, depth: usize) -> fmt::Result {
        for statement in statements {
            self.statement(statement, depth)?;
        }
        Ok(())
    }

    /// A line with the number of the next statement.
    fn numbered(&mut self, depth: usize, text: &str) -> fmt::Result {
        let number = self.next;
        self.next = self.next.saturating_add(1);
        let width = self.width;
        let indent = "  ".repeat(depth);
        writeln!(self.formatter, "{number:>width$}{indent}{text}")
    }

    /// A line without a number, such as `}`.
    fn plain(&mut self, depth: usize, text: &str) -> fmt::Result {
        let indent = "  ".repeat(depth);
        writeln!(
            self.formatter,
            "{:width$}{indent}{text}",
            "",
            width = self.width
        )
    }

    fn statement(&mut self, statement: &Statement, depth: usize) -> fmt::Result {
        match statement {
            Statement::If {
                condition,
                then,
                otherwise,
            } => {
                self.numbered(depth, &format!("if {} {{", local(*condition)))?;
                self.block(then, depth + 1)?;
                self.plain(depth, "} else {")?;
                self.block(otherwise, depth + 1)?;
                self.plain(depth, "}")
            }
            Statement::Switch { value, cases } => {
                self.numbered(depth, &format!("switch {} {{", local(*value)))?;
                let last = cases.len().saturating_sub(1);
                for (position, case) in cases.iter().enumerate() {
                    let name = if position == last {
                        "else".to_owned()
                    } else {
                        position.to_string()
                    };
                    self.plain(depth + 1, &format!("{name}:"))?;
                    self.block(case, depth + 2)?;
                }
                self.plain(depth, "}")
            }
            Statement::Loop(label, body) | Statement::Labeled(label, body) => {
                let word = if matches!(statement, Statement::Loop(..)) {
                    "loop"
                } else {
                    "block"
                };
                self.numbered(depth, &format!("{word} '{} {{", label.0))?;
                self.block(body, depth + 1)?;
                self.plain(depth, "}")
            }
            Statement::Stopped {
                value,
                signal,
                then,
            } => self.stopped(depth, *value, *signal, then),

            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Unwind { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Further(_)
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => self.numbered(depth, &simple(statement)),
        }
    }

    fn stopped(
        &mut self,
        depth: usize,
        value: LocalId,
        signal: LocalId,
        then: &Block,
    ) -> fmt::Result {
        let (value, signal) = (local(value), local(signal));
        self.numbered(depth, &format!("if stopped {value} {signal} {{"))?;
        self.block(then, depth + 1)?;
        self.plain(depth, "}")
    }
}

/// A statement without blocks inside, as one line.
fn simple(statement: &Statement) -> String {
    match statement {
        Statement::Let(target, value) => format!("{} = {}", local(*target), Printed(value)),
        Statement::Declare(target) => format!("declare {}", local(*target)),
        Statement::Set(target, value) => format!("set {} = {}", local(*target), local(*value)),
        Statement::SetGlobal(global, value) => format!("set g{} = {}", global.0, local(*value)),
        Statement::SetField {
            object,
            field,
            value,
        } => format!("set {}.{field} = {}", local(*object), local(*value)),
        Statement::TrySet {
            changed,
            result,
            array,
            position,
            first,
            second,
        } => try_set_text(*changed, *result, *array, *position, *first, *second),
        Statement::TryPush {
            changed,
            result,
            array,
            first,
            second,
            objects,
        } => try_push_text(*changed, *result, *array, *first, *second, *objects),
        Statement::Unwind { value, signal } => {
            format!("unwind {} {}", local(*value), local(*signal))
        }
        Statement::Break(label) => format!("break '{}", label.0),
        Statement::Continue(label) => format!("continue '{}", label.0),
        Statement::Return(value) => format!("return {}", local(*value)),
        Statement::Further(values) => format!("further {}", locals(values)),
        Statement::Panic(message, _) => format!("panic {}", local(*message)),
        Statement::Dup(target) => format!("dup {}", local(*target)),
        Statement::Drop(target) => format!("drop {}", local(*target)),
        Statement::If { .. }
        | Statement::Switch { .. }
        | Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Stopped { .. } => String::new(),
    }
}

/// A `TrySet` as one line.
fn try_set_text(
    changed: LocalId,
    result: LocalId,
    array: LocalId,
    position: LocalId,
    first: LocalId,
    second: Option<LocalId>,
) -> String {
    let words = match second {
        Some(second) => format!("{} {}", local(first), local(second)),
        None => local(first),
    };
    let (changed, result, array, position) =
        (local(changed), local(result), local(array), local(position));
    format!("try set {changed} {result} = {array}[{position}] = {words}")
}

/// A `TryPush` as one line.
fn try_push_text(
    changed: LocalId,
    result: LocalId,
    array: LocalId,
    first: LocalId,
    second: Option<LocalId>,
    objects: Option<LocalId>,
) -> String {
    let words = match second {
        Some(second) => format!("{} {}", local(first), local(second)),
        None => local(first),
    };
    let objects = objects.map_or_else(String::new, |objects| {
        format!(" objects {}", local(objects))
    });
    let (changed, result, array) = (local(changed), local(result), local(array));
    format!("try push {changed} {result} <- {array} = {words}{objects}")
}

/// A value or a static object as people read it.
struct Printed<'value, T>(&'value T);

impl Display for Printed<'_, Value> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let text = match self.0 {
            Value::Copy(from) => format!("copy {}", local(*from)),
            Value::Number(bits) => format!("number {bits}"),
            Value::Absent => "absent".to_owned(),
            Value::Static(id) => format!("static s{}", id.0),
            Value::Global(id) => format!("global g{}", id.0),
            Value::Arithmetic { .. }
            | Value::Negate { .. }
            | Value::Compare { .. }
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::Count { .. } => calculations::calculation(self.0),
            Value::Not(operand) => format!("not {}", local(*operand)),
            Value::Call(function, all, taken) => {
                format!("call f{}({})", function.0, arguments(all, *taken))
            }
            Value::CallClosure(closure, arguments) => {
                format!("call closure {}({})", local(*closure), locals(arguments))
            }
            Value::Runtime(function, arguments) => {
                format!("runtime {}({})", function.name(), locals(arguments))
            }
            Value::New { tag, fields } => format!("new {tag} {{{}}}", locals(fields)),
            Value::Closure(function, captured) => {
                format!("closure f{} {{{}}}", function.0, locals(captured))
            }
            Value::Array(elements) => format!("array [{}]", locals(elements)),
            Value::ArrayWide { words, elements } => {
                format!("array of {words} words [{}]", locals(elements))
            }
            Value::Field(object, field) => format!("field {}.{field}", local(*object)),
            Value::Tag(object) => format!("tag {}", local(*object)),
            Value::Further(call, position) => format!("further {}.{position}", local(*call)),
            Value::Length(object) => format!("length {}", local(*object)),
            Value::Element(array, position) => {
                format!("element {}[{}]", local(*array), local(*position))
            }
            Value::ElementWide {
                array,
                position,
                words,
                word,
            } => {
                format!(
                    "element {words} words word {word} of {}[{}]",
                    local(*array),
                    local(*position)
                )
            }
            Value::Types(bits) => {
                let bits: Vec<String> = bits.iter().map(|bit| type_bit(*bit)).collect();
                format!("types [{}]", bits.join(", "))
            }
            Value::Token(_) => "token".to_owned(),
        };
        formatter.write_str(&text)
    }
}

impl Display for Printed<'_, Static> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self.0 {
            Static::Text(text) => write!(formatter, "text \"{}\"", escaped(text)),
            Static::Object { kind, tag, fields } => {
                let fields = static_fields(fields);
                let kind = kind_name(*kind);
                write!(formatter, "{kind} {tag} {{{fields}}}")
            }
            Static::Array { kind, elements } => {
                let elements = static_fields(elements);
                let kind = kind_name(*kind);
                write!(formatter, "array {kind} [{elements}]")
            }
        }
    }
}

/// A local by its number, as the printed form and the messages of the check write it.
#[must_use]
pub fn local(LocalId(id): LocalId) -> String {
    format!("l{id}")
}

fn locals(list: &[LocalId]) -> String {
    let list: Vec<String> = list.iter().map(|id| local(*id)).collect();
    list.join(", ")
}

/// The arguments of a call, or the parameters of a function, with those that the function takes over.
fn arguments(list: &[LocalId], taken: Taken) -> String {
    let list = list.iter().enumerate();
    let list: Vec<String> = list
        .map(|(position, id)| {
            let take = if taken.has(position) { "take " } else { "" };
            format!("{take}{}", local(*id))
        })
        .collect();
    list.join(", ")
}

/// A local with its name and class, for the list of locals.
fn described(position: usize, local: &Local) -> String {
    let class = match local.class {
        Class::Number => "number".to_owned(),
        Class::Object if local.holds == Holds::Cell => "cell".to_owned(),
        Class::Object => "object".to_owned(),
        Class::Unknown { types, bit } => format!("object if {} bit {bit}", self::local(types)),
    };
    let class = match local.holds {
        Holds::Value | Holds::Cell => class,
        Holds::Kept => format!("{class}, kept by the caller"),
        Holds::Handler(EffectId(effect)) => format!("{class}, handler of e{effect}"),
        Holds::Member(MemberId(member)) => format!("{class}, member m{member}"),
    };
    format!("l{position} {} ({class})", local.name)
}

fn type_bit(bit: TypeBit) -> String {
    match bit {
        TypeBit::Number => "number".to_owned(),
        TypeBit::Object => "object".to_owned(),
        TypeBit::Closing => "closing object".to_owned(),
        TypeBit::Nullable => "optional object".to_owned(),
        TypeBit::From { types, bit } => format!("{} bit {bit}", local(types)),
    }
}

fn static_fields(fields: &[StaticField]) -> String {
    fields
        .iter()
        .map(|field| match field {
            StaticField::Number(bits) => format!("number {bits}"),
            StaticField::Static(id) => format!("s{}", id.0),
            StaticField::Code(id) => format!("code f{}", id.0),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Fields => "fields",
        Kind::Closure => "closure",
        Kind::Text => "text",
        Kind::Numbers => "numbers",
        Kind::Objects => "objects",
        Kind::Native => "native",
    }
}

fn escaped(text: &str) -> String {
    let mut escaped = String::new();
    for character in text.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// How many digits the largest number of a statement has, at least one.
fn digits(count: u32) -> usize {
    count.saturating_sub(1).max(1).to_string().len()
}
