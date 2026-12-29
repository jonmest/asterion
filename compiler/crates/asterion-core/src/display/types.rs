//! Types as text.

use std::fmt;

use crate::ty::Ty;

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer(integer) => f.write_str(integer.name()),
            Self::Float(integer) => f.write_str(integer.name()),
            Self::Char => f.write_str("Char"),
            Self::Bool => f.write_str("Bool"),
            Self::String => f.write_str("String"),
            Self::Unit => f.write_str("Unit"),
            Self::Never => f.write_str("Never"),
            Self::Parameter(name) => f.write_str(name),
            Self::Named {
                name, arguments, ..
            }
            | Self::Effect {
                name, arguments, ..
            } => write!(f, "{name}{}", TypeArguments(arguments)),
            Self::Array(element) => write!(f, "Array[{element}]"),
            Self::Associated(ty) => write!(f, "{}.{}", ty.of, ty.name),
            Self::Tuple(parts) => write!(f, "({})", list(parts)),
            Self::Function {
                parameters,
                result,
                effects,
            } => {
                write!(f, "fn({}) -> {result}{}", list(parameters), After(effects))
            }
            Self::Row(effects) => match &effects[..] {
                [only] => write!(f, "{only}"),
                _ => write!(f, "({})", list(effects)),
            },
        }
    }
}

/// ` does Fail[i32]`, or nothing if there are no effects.
pub(crate) struct After<'types>(pub(crate) &'types Ty);

impl fmt::Display for After<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_pure() {
            return Ok(());
        }
        write!(f, " does {}", self.0)
    }
}

/// `[i32, Bool]`, or nothing if there are none.
pub(crate) struct TypeArguments<'types>(pub(crate) &'types [Ty]);

impl fmt::Display for TypeArguments<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return Ok(());
        }
        write!(f, "[{}]", list(self.0))
    }
}

fn list(types: &[Ty]) -> String {
    let types: Vec<_> = types.iter().map(Ty::to_string).collect();
    types.join(", ")
}
