//! Lowers the functions that every target has itself, and the text of values.

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_core::{BuiltIn, ExprId, Integer, TextOperation, Ty};

use crate::lower::function::{Lowering, Valued};
use crate::lower::types;
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{Block, Compared, Comparison, Statement, Value};

impl Lowering<'_, '_> {
    /// A function that every target has itself.
    pub(crate) fn built_in(&mut self, function: BuiltIn, arguments: &[ExprId]) -> Lowered<Valued> {
        let mut values = Vec::new();
        for argument in arguments {
            values.push(self.expression(*argument)?);
        }
        match (function, values.as_slice()) {
            (BuiltIn::ArrayLength, [array]) => {
                let usize = Ty::Integer(Integer::Usize);
                self.assign("length", usize, Value::Length(array.local))
            }
            (BuiltIn::ArrayElement, [array, position]) => self.element_at(array, position),
            (BuiltIn::ByteLength, [text]) => {
                let usize = Ty::Integer(Integer::Usize);
                self.assign("length", usize, Value::Length(text.local))
            }
            (BuiltIn::Text(operation), _) => self.text_operation(operation, &values),
            (BuiltIn::Quote, [text]) => {
                let quoted = Value::Runtime(RuntimeFunction::Quote, vec![text.local]);
                self.assign("quoted", Ty::String, quoted)
            }
            (BuiltIn::QuoteCharacter, [character]) => {
                let quoted = Value::Runtime(RuntimeFunction::QuoteCharacter, vec![character.local]);
                self.assign("quoted", Ty::String, quoted)
            }
            _ => Err(Problem::NotYet(Feature::BuiltIn(function.name()))),
        }
    }

    /// Searching and changing text, with a function of the runtime library.
    fn text_operation(&mut self, operation: TextOperation, values: &[Valued]) -> Lowered<Valued> {
        let (runtime, ty) = match operation {
            TextOperation::Contains => (RuntimeFunction::TextContains, Ty::Bool),
            TextOperation::StartsWith => (RuntimeFunction::TextStartsWith, Ty::Bool),
            TextOperation::EndsWith => (RuntimeFunction::TextEndsWith, Ty::Bool),
            TextOperation::Replace => (RuntimeFunction::TextReplace, Ty::String),
            TextOperation::Split
            | TextOperation::SplitFirst
            | TextOperation::Lines
            | TextOperation::TrimStart
            | TextOperation::TrimEnd
            | TextOperation::Join
            | TextOperation::Repeat
            | TextOperation::Reverse
            | TextOperation::ToUpper
            | TextOperation::ToLower
            | TextOperation::CharCount
            | TextOperation::Take
            | TextOperation::Skip
            | TextOperation::PadStart
            | TextOperation::PadEnd
            | TextOperation::WithoutStart
            | TextOperation::WithoutEnd => {
                let name = BuiltIn::Text(operation).name();
                return Err(Problem::NotYet(Feature::BuiltIn(name)));
            }
        };
        let arguments = values.iter().map(|value| value.local).collect();
        self.assign("text", ty, Value::Runtime(runtime, arguments))
    }

    /// The element at a position of an array, which panics if there is none (EXP-42).
    fn element_at(&mut self, array: &Valued, position: &Valued) -> Lowered<Valued> {
        let Ty::Array(element) = &array.ty else {
            return Err(Problem::Broken(
                "an element of something that is not an array",
            ));
        };
        let element = (**element).clone();
        let usize = Ty::Integer(Integer::Usize);
        let length = self.assign("length", usize, Value::Length(array.local))?;
        let inside = Value::Compare {
            operator: Comparison::Less,
            compared: Compared::Number(NumberType::Usize),
            left: position.local,
            right: length.local,
        };
        let inside = self.assign("inside", Ty::Bool, inside)?;
        let (outside, ()) = self.block(|this| {
            let arguments = vec![position.local, length.local];
            let none = Value::Runtime(RuntimeFunction::NoElement, arguments);
            this.assign("none", Ty::Never, none)?;
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: inside.local,
            then: Block::default(),
            otherwise: outside,
        });
        self.assign(
            "element",
            element,
            Value::Element(array.local, position.local),
        )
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
            (Ty::Bool, None) => return self.bool_text(value.local),
            (_, None) => return Err(Problem::Broken("the text of a value without one")),
        };
        let mut arguments = vec![value.local];
        if let Some(code) = code {
            arguments.push(self.number(Ty::Unit, code)?.local);
        }
        self.assign("text", Ty::String, Value::Runtime(runtime, arguments))
    }

    /// `true` or `false`.
    fn bool_text(&mut self, value: crate::tree::LocalId) -> Lowered<Valued> {
        let result = self.local_of("text", &Ty::String)?;
        self.emit(Statement::Declare(result));
        let mut branch = |this: &mut Self, text: &str| -> Lowered<Block> {
            let text = this.context.text(text)?;
            let (block, ()) = this.block(|this| {
                let text = this.assign("text", Ty::String, Value::Static(text))?;
                this.emit(Statement::Set(result, text.local));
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
        Ok(Valued {
            local: result,
            ty: Ty::String,
        })
    }

    /// Texts after each other.
    pub(crate) fn join(&mut self, parts: &[ExprId]) -> Lowered<Valued> {
        let mut joined: Option<Valued> = None;
        for part in parts {
            let part = self.expression(*part)?;
            joined = Some(match joined {
                None => part,
                Some(before) => {
                    let arguments = vec![before.local, part.local];
                    let value = Value::Runtime(RuntimeFunction::TextJoin, arguments);
                    self.assign("joined", Ty::String, value)?
                }
            });
        }
        match joined {
            Some(joined) => Ok(joined),
            None => {
                let empty = self.context.text("")?;
                self.assign("text", Ty::String, Value::Static(empty))
            }
        }
    }
}
