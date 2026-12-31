//! The type of a top-level `let` that is written without one, when the value is one literal and
//! its syntax alone shows the type (TYP-16).

use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::modules::names::Primitive;

use super::missing;

/// Why a top-level `let` without a written type is refused.
pub(crate) enum NeedsType {
    /// The value is not one literal. The types that it could be written with, if it shows them.
    NotALiteral(Vec<String>),
    /// An integer that does not fit `i32`: its text, and a type that holds it.
    TooLarge(String, Option<Primitive>),
}

impl NeedsType {
    /// The types that fit the value, if it shows them.
    pub(crate) fn types(&self) -> Vec<String> {
        match self {
            Self::NotALiteral(found) => found.clone(),
            Self::TooLarge(_, wider) => wider.iter().map(|ty| ty.name().to_owned()).collect(),
        }
    }

    /// What to tell the person, for the value called `name`.
    pub(crate) fn message(&self, name: &str) -> String {
        let start = "a top-level `let` needs a type";
        match self {
            Self::NotALiteral(found) => {
                let example = match found.as_slice() {
                    [only] => format!("`let {name}: {only} = ...`"),
                    [first, second] => {
                        format!("`let {name}: {first} = ...` or `let {name}: {second} = ...`")
                    }
                    _ => "`let limit: i32 = 10`".to_owned(),
                };
                format!("{start}, as in {example}")
            }
            Self::TooLarge(text, wider) => {
                let write = match wider {
                    Some(ty) => format!("write `let {name}: {} = ...`", ty.name()),
                    None => "no type for whole numbers is that large".to_owned(),
                };
                format!(
                    "{start}, because `{text}` is too large for `i32`, which ends at 2147483647: \
                     {write}"
                )
            }
        }
    }
}

/// The type of a top-level `let` without a written type: the type of its literal, or why it needs
/// one.
pub(crate) fn of_constant(value: Option<&ast::Expr>) -> Result<Primitive, NeedsType> {
    match value.map_or(Shown::Other, of_expression) {
        Shown::Type(ty) => return Ok(ty),
        Shown::TooLarge(text, wider) => return Err(NeedsType::TooLarge(text, wider)),
        Shown::Other => {}
    }
    if let Some(ast::Expr::StringLit(_)) = value {
        return Ok(Primitive::String);
    }
    Err(NeedsType::NotALiteral(
        value.map(missing::of_value).unwrap_or_default(),
    ))
}

enum Shown {
    Type(Primitive),
    /// The text, and a type that holds it.
    TooLarge(String, Option<Primitive>),
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sign {
    Plain,
    Minus,
}

impl Sign {
    /// The largest size that a number with this sign can have in a type of `bits` bits.
    fn largest(self, bits: u32) -> u128 {
        match self {
            Self::Plain => (1_u128 << (bits - 1)) - 1,
            Self::Minus => 1_u128 << (bits - 1),
        }
    }

    fn written(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Minus => "-",
        }
    }
}

/// A literal, or a number with a minus sign in front of it.
fn of_expression(value: &ast::Expr) -> Shown {
    if let ast::Expr::Literal(literal) = value {
        return of_literal(literal, Sign::Plain);
    }
    if let ast::Expr::UnaryExpr(unary) = value
        && let Some(ast::Expr::Literal(literal)) = unary.operand()
        && asterion_syntax::child_tokens(unary.syntax()).any(|t| t.kind() == SyntaxKind::Minus)
    {
        return of_literal(&literal, Sign::Minus);
    }
    Shown::Other
}

fn of_literal(literal: &ast::Literal, sign: Sign) -> Shown {
    let mut tokens = asterion_syntax::child_tokens(literal.syntax());
    let Some(token) = tokens.find(|token| !token.kind().is_trivia()) else {
        return Shown::Other;
    };
    let kind = token.kind();
    let is_number = kind == SyntaxKind::Integer || kind == SyntaxKind::Float;
    if sign == Sign::Minus && !is_number {
        return Shown::Other;
    }
    if kind == SyntaxKind::Integer {
        return integer(&token, sign);
    }
    if kind == SyntaxKind::Float {
        let suffix = suffix_of(token.text(), &[Primitive::F32, Primitive::F64]);
        return Shown::Type(suffix.unwrap_or(Primitive::F64));
    }
    if kind == SyntaxKind::Char {
        return Shown::Type(Primitive::Char);
    }
    if kind == SyntaxKind::TrueKw || kind == SyntaxKind::FalseKw {
        return Shown::Type(Primitive::Bool);
    }
    Shown::Other
}

const INTEGERS: [Primitive; 9] = [
    Primitive::I8,
    Primitive::I16,
    Primitive::I32,
    Primitive::I64,
    Primitive::U8,
    Primitive::U16,
    Primitive::U32,
    Primitive::U64,
    Primitive::Usize,
];

fn suffix_of(text: &str, among: &[Primitive]) -> Option<Primitive> {
    among.iter().copied().find(|ty| text.ends_with(ty.name()))
}

fn integer(token: &SyntaxToken, sign: Sign) -> Shown {
    let text = token.text();
    let (radix, digits) = match text.get(..2) {
        Some("0x" | "0X") => (16, text.get(2..).unwrap_or_default()),
        Some("0o" | "0O") => (8, text.get(2..).unwrap_or_default()),
        Some("0b" | "0B") => (2, text.get(2..).unwrap_or_default()),
        _ => (10, text),
    };
    if let Some(ty) = suffix_of(digits, &INTEGERS) {
        return Shown::Type(ty);
    }
    if radix == 10
        && let Some(ty) = suffix_of(digits, &[Primitive::F32, Primitive::F64])
    {
        return Shown::Type(ty);
    }
    let digits: String = digits.chars().filter(|c| *c != '_').collect();
    let Ok(value) = u128::from_str_radix(&digits, radix) else {
        return Shown::TooLarge(text.to_owned(), None);
    };
    if value <= Sign::largest(sign, 32) {
        return Shown::Type(Primitive::I32);
    }
    let shown = format!("{}{text}", sign.written());
    let wider = if value <= sign.largest(64) {
        Some(Primitive::I64)
    } else if sign == Sign::Plain && value <= u128::from(u64::MAX) {
        Some(Primitive::U64)
    } else {
        None
    };
    Shown::TooLarge(shown, wider)
}
