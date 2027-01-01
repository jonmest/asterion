//! Lowers the functions that write bytes as text and read them again, which are all in the runtime library.

use asterion_abi::RuntimeFunction;
use asterion_core::{CodingOperation, Integer, Ty};
use asterion_mir::Value;

use crate::code::function::{Lowering, Valued};
use crate::problem::Lowered;

impl Lowering<'_, '_> {
    /// A loop over bytes, with its arguments.
    pub(super) fn coding(
        &mut self,
        operation: CodingOperation,
        values: &[Valued],
    ) -> Lowered<Valued> {
        let bytes = Ty::Array(Box::new(Ty::Integer(Integer::U8)));
        let (runtime, ty) = match operation {
            CodingOperation::ToBase64 => (RuntimeFunction::BytesToBase64, Ty::String),
            CodingOperation::FromBase64 => {
                (RuntimeFunction::BytesFromBase64, self.option_type(bytes)?)
            }
            CodingOperation::ToHex => (RuntimeFunction::BytesToHex, Ty::String),
            CodingOperation::FromHex => (RuntimeFunction::BytesFromHex, self.option_type(bytes)?),
            CodingOperation::ToPercent => (RuntimeFunction::TextToPercent, Ty::String),
            CodingOperation::FromPercent => (RuntimeFunction::TextFromPercent, Ty::String),
            CodingOperation::FromPercentExactly => (
                RuntimeFunction::TextFromPercentExactly,
                self.option_type(Ty::String)?,
            ),
            CodingOperation::ToHtml => (RuntimeFunction::TextToHtml, Ty::String),
            CodingOperation::HtmlPlain => (RuntimeFunction::TextHtmlPlain, Ty::Bool),
            CodingOperation::InBase => (RuntimeFunction::DigitsInBase, Ty::String),
            CodingOperation::InBaseSigned => (RuntimeFunction::DigitsInBaseSigned, Ty::String),
        };
        let locals = values
            .iter()
            .map(Valued::local)
            .collect::<Lowered<Vec<_>>>()?;
        self.assign("coded", ty, Value::Runtime(runtime, locals))
    }
}
