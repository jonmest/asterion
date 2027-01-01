//! Lowers the functions that every target has itself, and the text of values.

use std::mem;

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_core::{
    BuiltIn, CellOperation, ExprId, Integer, RegexOperation, TestOperation, TextOperation, Ty,
    WholeOperation, ZoneOperation,
};

use crate::built_in::tasks;
use crate::code::function::{Lowering, Valued};
use crate::problem::{Feature, FlatKey, Lowered, Problem};
use crate::types;
use asterion_mir::{Block, Class, LocalId, Statement, Value};

/// Whether a function asks for something outside of the program, or writes there.
fn is_of_system(function: BuiltIn) -> bool {
    matches!(
        function,
        BuiltIn::Zone(_) | BuiltIn::Test(_) | BuiltIn::Reached | BuiltIn::WriteNote
    )
}

impl Lowering<'_, '_> {
    /// A function that every target has itself.
    pub(crate) fn built_in(&mut self, function: BuiltIn, arguments: &[ExprId]) -> Lowered<Valued> {
        if let Some(array) = self.array_built_in(function, arguments) {
            return array;
        }
        if let BuiltIn::Collection(operation) = function {
            return self.collection(operation, arguments);
        }
        let mut values = Vec::new();
        for argument in arguments {
            values.push(self.expression(*argument)?);
        }
        match (function, values.as_slice()) {
            (BuiltIn::ArrayLength | BuiltIn::ByteLength, _) => self.length_of(&values),
            (BuiltIn::Text(operation), _) => self.text_operation(operation, &values),
            (BuiltIn::Quote, [text]) => {
                let quoted = Value::Runtime(RuntimeFunction::Quote, vec![text.local()?]);
                self.assign("quoted", Ty::String, quoted)
            }
            (BuiltIn::Cell(operation), _) => self.cell_built_in(operation, &values),
            (BuiltIn::WithPoint, [digits, places]) => {
                let arguments = vec![digits.local()?, places.local()?];
                let written = Value::Runtime(RuntimeFunction::WithPoint, arguments);
                self.assign("pointed", Ty::String, written)
            }
            (BuiltIn::ParseBase, [text, base]) => {
                let arguments = vec![text.local()?, base.local()?];
                let read = Value::Runtime(RuntimeFunction::ParseBase, arguments);
                self.assign("parsed", Ty::Integer(Integer::U64), read)
            }
            (BuiltIn::JsonText, [json]) => {
                let written = Value::Runtime(RuntimeFunction::JsonText, vec![json.local()?]);
                self.assign("written", Ty::String, written)
            }
            (BuiltIn::Crypto(operation), _) => self.crypto(operation, &values),
            (BuiltIn::Regex(operation), _) => self.regex_built_in(operation, &values),
            (BuiltIn::Sqlite(operation), _) => self.sqlite(operation, &values),
            (BuiltIn::Coding(operation), _) => self.coding(operation, &values),
            (BuiltIn::Compress(operation), _) => self.compress(operation, &values),
            (BuiltIn::Grpc(operation), _) => self.grpc(operation, &values),
            (function, _) if is_of_system(function) => self.of_system(function, &values),
            (BuiltIn::QuoteCharacter, [character]) => {
                let quoted =
                    Value::Runtime(RuntimeFunction::QuoteCharacter, vec![character.local()?]);
                self.assign("quoted", Ty::String, quoted)
            }
            (
                BuiltIn::CharCode
                | BuiltIn::CharFromCode
                | BuiltIn::CharIsLetter
                | BuiltIn::Chars
                | BuiltIn::FromChars
                | BuiltIn::Bytes
                | BuiltIn::FromBytes
                | BuiltIn::FromBytesPart
                | BuiltIn::IsWholeNumber
                | BuiltIn::IsDecimalNumber,
                _,
            ) => self.text_built_in(function, &values),
            (function, _) if is_number(function) => self.number_built_in(function, &values),
            _ => Err(Problem::NotYet(Feature::BuiltIn(function.name()))),
        }
    }

    /// How many elements an array or bytes a text has. The units of text are its bytes here.
    fn length_of(&mut self, values: &[Valued]) -> Lowered<Valued> {
        let [value] = values else {
            return Err(Problem::Broken(
                "the length of something other than one value",
            ));
        };
        let usize = Ty::Integer(Integer::Usize);
        self.assign("length", usize, Value::Length(value.local()?))
    }

    /// A function of `std/core/cell`, whose cells hold objects (PRG-121).
    fn cell_built_in(&mut self, operation: CellOperation, values: &[Valued]) -> Lowered<Valued> {
        if let Some(cell) = values.first()
            && self.context.is_flat(&cell.ty, &self.scope)?
            && let Ty::Named { id, .. } = &cell.ty
        {
            return Err(Problem::DisabledFlat(Box::new(FlatKey::Named(*id))));
        }
        match (operation, values) {
            (CellOperation::Swap, [cell, value]) => {
                let arguments = vec![cell.local()?, value.local()?];
                let before = Value::Runtime(RuntimeFunction::CellSwap, arguments);
                self.assign("before", value.ty.clone(), before)
            }
            (CellOperation::Read, [cell]) => {
                let ty = tasks::argument_of(&cell.ty)?;
                let now = Value::Runtime(RuntimeFunction::CellRead, vec![cell.local()?]);
                self.assign("now", ty, now)
            }
            (CellOperation::Replace, [cell, before, after]) => {
                let arguments = vec![cell.local()?, before.local()?, after.local()?];
                let is_done = Value::Runtime(RuntimeFunction::CellReplace, arguments);
                self.assign("is_done", Ty::Bool, is_done)
            }
            _ => Err(Problem::Broken("a function of a cell with other arguments")),
        }
    }

    /// A function of `std/text/regex` (PRG-51).
    fn regex_built_in(&mut self, operation: RegexOperation, values: &[Valued]) -> Lowered<Valued> {
        match operation {
            RegexOperation::Valid => match values {
                [pattern] => {
                    let found = Value::Runtime(RuntimeFunction::RegexValid, vec![pattern.local()?]);
                    self.assign("problem", Ty::String, found)
                }
                _ => Self::regex_not_yet(operation),
            },
            RegexOperation::IsMatch => match values {
                [pattern, text] => {
                    let locals = vec![pattern.local()?, text.local()?];
                    let found = Value::Runtime(RuntimeFunction::RegexIsMatch, locals);
                    self.assign("is_match", Ty::Bool, found)
                }
                _ => Self::regex_not_yet(operation),
            },
            RegexOperation::Matches => match values {
                [pattern, text, most, between] => {
                    let places = Ty::Array(Box::new(Ty::Integer(Integer::I64)));
                    let ty = Ty::Tuple([places, Ty::Array(Box::new(Ty::String))].into());
                    let locals = vec![
                        pattern.local()?,
                        text.local()?,
                        most.local()?,
                        between.local()?,
                    ];
                    let found = Value::Runtime(RuntimeFunction::RegexMatches, locals);
                    self.assign("matches", ty, found)
                }
                _ => Self::regex_not_yet(operation),
            },
            RegexOperation::GroupNames => match values {
                [pattern] => {
                    let ty = Ty::Array(Box::new(Ty::String));
                    let names =
                        Value::Runtime(RuntimeFunction::RegexGroupNames, vec![pattern.local()?]);
                    self.assign("names", ty, names)
                }
                _ => Self::regex_not_yet(operation),
            },
        }
    }

    /// A function of `std/text/regex` whose arity does not fit.
    fn regex_not_yet(operation: RegexOperation) -> Lowered<Valued> {
        Err(Problem::NotYet(Feature::BuiltIn(
            BuiltIn::Regex(operation).name(),
        )))
    }

    /// A question to the database of time zones, `reached(point)` for the coverage, `write_note(text)` on
    /// the standard error, or a function for tests.
    fn of_system(&mut self, function: BuiltIn, values: &[Valued]) -> Lowered<Valued> {
        let locals = values
            .iter()
            .map(Valued::local)
            .collect::<Lowered<Vec<_>>>()?;
        if let BuiltIn::Zone(operation) = function {
            return self.zone(operation, locals);
        }
        if function == BuiltIn::WriteNote {
            let written = Value::Runtime(RuntimeFunction::PrintErrorLine, locals);
            return self.assign("written", Ty::Unit, written);
        }
        if let BuiltIn::Test(operation) = function {
            return self.of_test(operation, locals);
        }
        self.noted(RuntimeFunction::Reached, locals)
    }

    /// `test_seed()`, which `asterion test` was given, or `test_note(text)` or `test_remark(text)` for
    /// the result of a test.
    fn of_test(&mut self, operation: TestOperation, locals: Vec<LocalId>) -> Lowered<Valued> {
        match operation {
            TestOperation::Seed => {
                let seed = Value::Runtime(RuntimeFunction::TestSeed, locals);
                self.assign("seed", Ty::Integer(Integer::U64), seed)
            }
            TestOperation::Note => self.noted(RuntimeFunction::TestNote, locals),
            TestOperation::Remark => self.noted(RuntimeFunction::TestRemark, locals),
        }
    }

    /// Calls a function of the runtime library that gives nothing.
    fn noted(&mut self, function: RuntimeFunction, locals: Vec<LocalId>) -> Lowered<Valued> {
        let noted = Value::Runtime(function, locals);
        self.local_value("noted", Class::Number, noted)?;
        self.unit()
    }

    /// `zone_is_known(name)`, `zone_offset(name, seconds)`, or `zone_names()`.
    fn zone(&mut self, operation: ZoneOperation, locals: Vec<LocalId>) -> Lowered<Valued> {
        let (name, ty, function) = match operation {
            ZoneOperation::IsKnown => ("is_known", Ty::Bool, RuntimeFunction::ZoneIsKnown),
            ZoneOperation::Offset => {
                let ty = Ty::Integer(Integer::I64);
                ("offset", ty, RuntimeFunction::ZoneOffset)
            }
            ZoneOperation::Names => {
                let ty = Ty::Array(Box::new(Ty::String));
                ("names", ty, RuntimeFunction::ZoneNames)
            }
        };
        self.assign(name, ty, Value::Runtime(function, locals))
    }

    /// A built-in function of characters or bytes, or text as characters or bytes.
    fn text_built_in(&mut self, function: BuiltIn, values: &[Valued]) -> Lowered<Valued> {
        match (function, values) {
            (BuiltIn::CharCode, [character]) => {
                let ty = Ty::Integer(Integer::U32);
                // A character is its number.
                self.assign("code", ty, Value::Copy(character.local()?))
            }
            (BuiltIn::CharFromCode, [code]) => self.char_from_code(code.local()?),
            (BuiltIn::CharIsLetter, [character]) => self.is_letter(character.local()?),
            (BuiltIn::Chars, [text]) => {
                let ty = Ty::Array(Box::new(Ty::Char));
                let value = Value::Runtime(RuntimeFunction::TextChars, vec![text.local()?]);
                self.assign("characters", ty, value)
            }
            (BuiltIn::FromChars, [characters]) => {
                let value =
                    Value::Runtime(RuntimeFunction::TextFromChars, vec![characters.local()?]);
                self.assign("text", Ty::String, value)
            }
            (BuiltIn::Bytes, [text]) => {
                let ty = Ty::Array(Box::new(Ty::Integer(Integer::U8)));
                let value = Value::Runtime(RuntimeFunction::TextBytes, vec![text.local()?]);
                self.assign("bytes", ty, value)
            }
            (BuiltIn::FromBytes, [bytes]) => {
                let ty = self.option_type(Ty::String)?;
                let value = Value::Runtime(RuntimeFunction::TextFromBytes, vec![bytes.local()?]);
                self.assign("text", ty, value)
            }
            (BuiltIn::FromBytesPart, [bytes, from, to]) => {
                let ty = self.option_type(Ty::String)?;
                let value = Value::Runtime(
                    RuntimeFunction::TextFromBytesPart,
                    vec![bytes.local()?, from.local()?, to.local()?],
                );
                self.assign("text", ty, value)
            }
            (BuiltIn::IsWholeNumber, [text]) => {
                let value = Value::Runtime(RuntimeFunction::IsWholeNumber, vec![text.local()?]);
                self.assign("whole", Ty::Bool, value)
            }
            (BuiltIn::IsDecimalNumber, [text]) => {
                let value = Value::Runtime(RuntimeFunction::IsDecimalNumber, vec![text.local()?]);
                self.assign("decimal", Ty::Bool, value)
            }
            _ => Err(Problem::NotYet(Feature::BuiltIn(function.name()))),
        }
    }

    /// The prelude type `Option` with this element type.
    pub(super) fn option_type(&self, element: Ty) -> Lowered<Ty> {
        let option = self.context.core.known.option;
        let option = option.ok_or(Problem::Broken("the prelude has no Option type"))?;
        let declaration = self.context.declaration(option)?;
        Ok(Ty::Named {
            id: declaration.id,
            name: declaration.name.clone(),
            arguments: Box::new([element]),
        })
    }

    /// Searching and changing text, with a function of the runtime library.
    fn text_operation(&mut self, operation: TextOperation, values: &[Valued]) -> Lowered<Valued> {
        let elements = || Ty::Array(Box::new(Ty::String));
        let (runtime, ty) = match operation {
            TextOperation::Contains => (RuntimeFunction::TextContains, Ty::Bool),
            TextOperation::StartsWith => (RuntimeFunction::TextStartsWith, Ty::Bool),
            TextOperation::EndsWith => (RuntimeFunction::TextEndsWith, Ty::Bool),
            TextOperation::Find => (RuntimeFunction::TextFind, Ty::Integer(Integer::I64)),
            TextOperation::RFind => (RuntimeFunction::TextRFind, Ty::Integer(Integer::I64)),
            TextOperation::Split => (RuntimeFunction::TextSplit, elements()),
            TextOperation::SplitFirst => (RuntimeFunction::TextSplitFirst, elements()),
            TextOperation::SplitLast => (RuntimeFunction::TextSplitLast, elements()),
            TextOperation::Lines => (RuntimeFunction::TextLines, elements()),
            TextOperation::Words => (RuntimeFunction::TextWords, elements()),
            TextOperation::TrimStart => (RuntimeFunction::TextTrimStart, Ty::String),
            TextOperation::TrimEnd => (RuntimeFunction::TextTrimEnd, Ty::String),
            TextOperation::Trim => (RuntimeFunction::TextTrim, Ty::String),
            TextOperation::Replace => (RuntimeFunction::TextReplace, Ty::String),
            TextOperation::Join => (RuntimeFunction::TextJoinParts, Ty::String),
            TextOperation::Repeat => (RuntimeFunction::TextRepeat, Ty::String),
            TextOperation::JsonEscaped => (RuntimeFunction::TextJsonEscaped, Ty::String),
            TextOperation::ToUpper => (RuntimeFunction::TextToUpper, Ty::String),
            TextOperation::ToLower => (RuntimeFunction::TextToLower, Ty::String),
            TextOperation::CharCount => {
                (RuntimeFunction::TextCharCount, Ty::Integer(Integer::Usize))
            }
            TextOperation::Unit => (RuntimeFunction::TextUnit, Ty::Integer(Integer::U32)),
            TextOperation::Part => (RuntimeFunction::TextPart, Ty::String),
            TextOperation::Until => (RuntimeFunction::TextUntil, Ty::Integer(Integer::Usize)),
            TextOperation::StandsAt => (RuntimeFunction::TextStandsAt, Ty::Bool),
            TextOperation::Units => return self.length_of(values),
            TextOperation::Take => (RuntimeFunction::TextTake, Ty::String),
            TextOperation::Skip => (RuntimeFunction::TextSkip, Ty::String),
            TextOperation::PadStart => (RuntimeFunction::TextPadStart, Ty::String),
            TextOperation::PadEnd => (RuntimeFunction::TextPadEnd, Ty::String),
            TextOperation::WithoutStart => (RuntimeFunction::TextWithoutStart, Ty::String),
            TextOperation::WithoutEnd => (RuntimeFunction::TextWithoutEnd, Ty::String),
        };
        let arguments = values
            .iter()
            .map(Valued::local)
            .collect::<Lowered<Vec<_>>>()?;
        self.assign("text", ty, Value::Runtime(runtime, arguments))
    }

    /// The text of a number, `Char`, or `Bool` (TYP-50).
    pub(crate) fn text_of(&mut self, ty: &Ty, value: ExprId) -> Lowered<Valued> {
        let value = self.expression(value)?;
        let (runtime, code) = match (ty, types::number_of(ty)) {
            (_, Some(number)) => {
                let number = types::number_type(number);
                let runtime = match number {
                    NumberType::F32 | NumberType::F64 => RuntimeFunction::FloatText,
                    NumberType::I8
                    | NumberType::I16
                    | NumberType::I32
                    | NumberType::I64
                    | NumberType::U8
                    | NumberType::U16
                    | NumberType::U32
                    | NumberType::U64
                    | NumberType::Usize => RuntimeFunction::IntegerText,
                };
                (runtime, Some(number.code()))
            }
            (Ty::Char, None) => (RuntimeFunction::CharText, None),
            (Ty::Bool, None) => return self.bool_text(value.local()?),
            (_, None) => return Err(Problem::Broken("the text of a value without one")),
        };
        let mut arguments = vec![value.local()?];
        if let Some(code) = code {
            arguments.push(self.number(Ty::Unit, code)?.local()?);
        }
        self.assign("text", Ty::String, Value::Runtime(runtime, arguments))
    }

    /// `true` or `false`.
    fn bool_text(&mut self, value: LocalId) -> Lowered<Valued> {
        let result = self.local_of("text", &Ty::String)?;
        self.emit(Statement::Declare(result));
        let branch = |this: &mut Self, text: &str| -> Lowered<Block> {
            let text = this.context.text(text)?;
            let (block, ()) = this.block(|this| {
                let text = this.assign("text", Ty::String, Value::Static(text))?;
                this.emit(Statement::Set(result, text.local()?));
                Ok(())
            })?;
            Ok(block)
        };
        let then = branch(self, "true")?;
        let otherwise = branch(self, "false")?;
        self.emit(Statement::If {
            condition: value,
            then,
            otherwise,
        });
        Ok(Valued::one(result, Ty::String))
    }

    /// Texts after each other. Up to six at a time, because each text between is made only to be
    /// copied again.
    pub(crate) fn join(&mut self, parts: &[ExprId]) -> Lowered<Valued> {
        let mut waiting: Vec<LocalId> = Vec::new();
        for part in parts {
            if waiting.len() == MOST_JOINED {
                let joined = self.join_all(mem::take(&mut waiting))?;
                waiting.push(joined.local()?);
            }
            waiting.push(self.expression(*part)?.local()?);
        }
        self.join_all(waiting)
    }

    /// At most [`MOST_JOINED`] texts after each other.
    fn join_all(&mut self, mut texts: Vec<LocalId>) -> Lowered<Valued> {
        let runtime = match *texts.as_slice() {
            [] => return self.empty_text(),
            [local] => return Ok(Valued::one(local, Ty::String)),
            [_, _] => RuntimeFunction::TextJoin,
            [_, _, _] => RuntimeFunction::TextJoinThree,
            _ => RuntimeFunction::TextJoinSix,
        };
        while runtime == RuntimeFunction::TextJoinSix && texts.len() < MOST_JOINED {
            texts.push(self.empty_text()?.local()?);
        }
        self.assign("joined", Ty::String, Value::Runtime(runtime, texts))
    }

    fn empty_text(&mut self) -> Lowered<Valued> {
        let empty = self.context.text("")?;
        self.assign("text", Ty::String, Value::Static(empty))
    }
}

/// How many texts one function of the runtime library puts together.
const MOST_JOINED: usize = 6;

/// Whether a built-in function calculates with numbers.
fn is_number(function: BuiltIn) -> bool {
    matches!(
        function,
        BuiltIn::Fits(_)
            | BuiltIn::Read(_)
            | BuiltIn::Convert(..)
            | BuiltIn::Narrow(..)
            | BuiltIn::Count(..)
            | BuiltIn::Whole(
                WholeOperation::Wrapping(..)
                    | WholeOperation::Checked(..)
                    | WholeOperation::Saturating(..)
                    | WholeOperation::Pow
                    | WholeOperation::TryPow,
                _
            )
            | BuiltIn::Bits(..)
            | BuiltIn::Float(..)
    )
}
