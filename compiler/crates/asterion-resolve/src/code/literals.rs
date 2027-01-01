//! The values of numbers, characters, and strings (section 5 of the lexical chapter).

use asterion_diag::{Edge, Edit, ErrorReported, Hint, Location, Report};
use asterion_span::NodeId;
use asterion_span::SymbolTable;
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxToken};

use crate::code::body::BodyLowering;
use crate::code::tree::{Argument, Expr, Literal, Located, TextPart};
use crate::modules::names::Primitive;

/// A piece of a text.
#[derive(Debug, Clone)]
pub(super) enum Piece<T> {
    /// Fixed text, with its escapes read.
    Fixed(String),
    /// What is in a `${ }`.
    Value(T),
}

impl BodyLowering<'_> {
    /// Reports `-5.0.max(0.0)`, which is the negative of `5.0.max(0.0)`, and looks like a call on `-5.0`.
    // [GRM-17]
    pub(crate) fn negative_number(
        &mut self,
        unary: &ast::UnaryExpr,
        node: NodeId,
    ) -> Option<ErrorReported> {
        let operand = unary.operand()?;
        let number = number_before_dot(&operand)?;
        let is_minus = asterion_syntax::child_tokens(unary.syntax())
            .any(|token| token.kind() == SyntaxKind::Minus);
        if !is_minus {
            return None;
        }
        let digits = number.syntax().text().to_string();
        let whole = operand.syntax().text().to_string();
        let rest = whole.strip_prefix(&digits).unwrap_or_default();
        let rest = if rest.contains('\n') { ".f(...)" } else { rest };
        let place = |node: NodeId| self.base.place(node);
        let (start, end) = (place(node), place(self.node(&number)));
        let of_number = Hint {
            message: format!("if the number is negative, write `(-{digits}){rest}`"),
            edits: around(start, end),
        };
        let inner = place(self.node(&operand));
        let of_result = Hint {
            message: format!("if the result is to be negative, write `-({digits}{rest})`"),
            edits: around(inner, inner),
        };
        let message =
            format!("this is `-({digits}{rest})`: the `-` is applied last, after the call");
        let report = Report::new(SpecRule::GRM_17, start, message);
        let report = report.hint(of_number).hint(of_result);
        Some(self.base.diagnostics.error(report))
    }

    /// The value of the number, character, or `Bool` in `parent`.
    pub(crate) fn literal_token(&mut self, parent: &impl AstNode, node: NodeId) -> Expr {
        let mut tokens = asterion_syntax::child_tokens(parent.syntax())
            .filter(|token| !token.kind().is_trivia() && token.kind() != SyntaxKind::Minus);
        let Some(token) = tokens.next() else {
            return Expr::Error(self.base.missing(node));
        };
        let kind = token.kind();
        if let Some(literal) = token_literal(&token, self.base.names.program.symbols) {
            return Expr::Literal(literal);
        }
        if kind == SyntaxKind::Integer && !self.base.has_syntax_error() {
            let message = "this number is too large: the largest type, `u64`, ends at \
                           18446744073709551615";
            return Expr::Error(self.base.error(SpecRule::LEX_13, node, message));
        }
        Expr::Error(self.base.missing(node))
    }

    /// The value of a string. Without `${ }`, it is a literal.
    pub(crate) fn string(&mut self, text: &ast::StringLit) -> Expr {
        let parts = self.text_parts(text, OtherEscapes::Wrong);
        match parts[..] {
            [] => Expr::Literal(Literal::String(self.base.names.program.symbols.intern(""))),
            [TextPart::Fixed(text)] => Expr::Literal(Literal::String(text)),
            _ => Expr::Text(parts.iter().map(|part| self.displayed(*part)).collect()),
        }
    }

    /// The pieces of text of `sql"a ${x} b"`, and the values between them.
    // [EXP-29]
    pub(crate) fn template(&mut self, template: &ast::TemplateExpr, node: NodeId) -> Expr {
        let (Some(tag), Some(text)) = (template.tag(), template.text()) else {
            return Expr::Error(self.base.missing(node));
        };
        let function = self.tag(tag);
        let mut fragments = vec![String::new()];
        let mut values = Vec::new();
        for part in self.text_parts(&text, OtherEscapes::Kept) {
            match part {
                TextPart::Fixed(text) => {
                    let text = self.base.text(text);
                    if let Some(last) = fragments.last_mut() {
                        last.push_str(&text);
                    }
                }
                TextPart::Value(value) => {
                    let node = self.expressions[value].node;
                    values.push(self.add(Expr::Embedded(value), node));
                    fragments.push(String::new());
                }
            }
        }
        let symbols = self.base.names.program.symbols;
        let fragments = fragments
            .iter()
            .map(|text| Literal::String(symbols.intern(text)));
        let fragments: Vec<_> = fragments.collect();
        let fragments = fragments
            .into_iter()
            .map(|text| self.add(Expr::Literal(text), node));
        let fragments = fragments.collect();
        let lists = [fragments, values.into()].map(|elements| {
            let rest = None;
            self.add(Expr::List { elements, rest }, node)
        });
        let arguments = lists.map(|value| Argument {
            label: None,
            value,
            node,
        });
        Expr::Template {
            function,
            arguments: arguments.into(),
        }
    }

    /// Turns a value in a string into its text.
    fn displayed(&mut self, part: TextPart) -> TextPart {
        let TextPart::Value(value) = part else {
            return part;
        };
        let node = self.expressions[value].node;
        let content = Expr::Display(value);
        TextPart::Value(self.expressions.alloc(Located { content, node }))
    }

    fn text_parts(&mut self, text: &ast::StringLit, others: OtherEscapes) -> Box<[TextPart]> {
        let pieces = self.pieces(text, others, |this, interpolation| {
            let node = this.node(interpolation);
            this.optional_expr(interpolation.value().as_ref(), node)
        });
        let parts = pieces.into_iter().map(|piece| match piece {
            Piece::Fixed(text) => TextPart::Fixed(self.base.text_symbol(&text)),
            Piece::Value(value) => TextPart::Value(value),
        });
        parts.collect()
    }

    /// The pieces of a text, where `read` says what is in each `${ }`.
    pub(super) fn pieces<T>(
        &mut self,
        text: &ast::StringLit,
        others: OtherEscapes,
        mut read: impl FnMut(&mut Self, &ast::Interpolation) -> T,
    ) -> Vec<Piece<T>> {
        let elements: Vec<_> = text.syntax().children_with_tokens().collect();
        let is_raw = elements
            .first()
            .is_some_and(|quote| quote.kind() == SyntaxKind::RawQuote);
        let indentation = if is_raw {
            let last = elements.iter().rev().find_map(fixed_text);
            last.map_or(String::new(), |text| closing_indentation(&text))
        } else {
            String::new()
        };
        let mut parts = Vec::new();
        for (index, element) in elements.iter().enumerate() {
            if let Some(text) = fixed_text(element) {
                let text = if is_raw {
                    let before = index.checked_sub(1).and_then(|index| elements.get(index));
                    let around = [neighbor(before), neighbor(elements.get(index + 1))];
                    raw_text(&text, &indentation, around)
                } else {
                    unescaped(&text, others)
                };
                parts.push(Piece::Fixed(text));
            } else if let Some(interpolation) = element
                .as_node()
                .and_then(|node| ast::Interpolation::cast(node.clone()))
            {
                parts.push(Piece::Value(read(self, &interpolation)));
            }
        }
        parts
    }
}

/// The text of a string without `${ }`, such as the one after `extern`.
#[must_use]
pub fn plain_text(text: &ast::StringLit) -> Option<String> {
    fixed_text_in(text, OtherEscapes::Wrong)
}

fn fixed_text_in(text: &ast::StringLit, others: OtherEscapes) -> Option<String> {
    let mut parts = text.syntax().children_with_tokens();
    let is_fixed = text.syntax().children().next().is_none();
    let found = parts.find_map(|part| fixed_text(&part));
    is_fixed.then(|| unescaped(&found.unwrap_or_default(), others))
}

/// The text between two `"` after a tag if there are no values in it, as the function of the tag gets
/// it (EXP-29).
pub(crate) fn plain_text_for_tag(text: &ast::StringLit) -> Option<String> {
    let first = text.syntax().first_child_or_token()?;
    let is_plain = first.kind() != SyntaxKind::RawQuote;
    is_plain.then(|| fixed_text_in(text, OtherEscapes::Kept))?
}

fn fixed_text(element: &SyntaxElement) -> Option<String> {
    let token = element.as_token()?;
    (token.kind() == SyntaxKind::StringText).then(|| token.text().to_owned())
}

/// The value of a number, character, or `Bool`, or `None` for a number that does not fit 64 bits
/// or a character that is not one.
pub(crate) fn token_literal(token: &SyntaxToken, symbols: &SymbolTable) -> Option<Literal> {
    let (kind, text) = (token.kind(), token.text());
    if kind == SyntaxKind::Integer {
        integer(text)
    } else if kind == SyntaxKind::Float {
        Some(float(text, symbols))
    } else if kind == SyntaxKind::Char {
        character(text)
    } else {
        Some(Literal::Bool(kind == SyntaxKind::TrueKw))
    }
}

fn float(text: &str, symbols: &SymbolTable) -> Literal {
    let suffixes = [("f32", Primitive::F32), ("f64", Primitive::F64)];
    let found = suffixes
        .iter()
        .find_map(|(suffix, ty)| Some((text.strip_suffix(suffix)?, *ty)));
    let (digits, suffix) = found.map_or((text, None), |(digits, ty)| (digits, Some(ty)));
    let digits = digits.replace('_', "");
    Literal::Float {
        digits: symbols.intern(&digits),
        suffix,
    }
}

/// The value of a number such as `0xFF_u8`. Returns `None` if it does not fit 64 bits.
fn integer(text: &str) -> Option<Literal> {
    let found = Primitive::ALL
        .iter()
        .copied()
        .filter(|ty| ty.integer_range().is_some())
        .find_map(|ty| Some((text.strip_suffix(ty.name())?, ty)));
    let (digits, suffix) = found.map_or((text, None), |(digits, ty)| (digits, Some(ty)));
    let digits = digits.replace('_', "");
    let prefixes = [("0x", 16), ("0o", 8), ("0b", 2)];
    let without_prefix = prefixes
        .iter()
        .find_map(|(prefix, radix)| Some((digits.strip_prefix(prefix)?, *radix)));
    let (digits, radix) = without_prefix.unwrap_or((&digits, 10));
    let value = u64::from_str_radix(digits, radix).ok()?;
    Some(Literal::Integer { value, suffix })
}

fn character(text: &str) -> Option<Literal> {
    let inner = text.strip_prefix('\'')?.strip_suffix('\'')?;
    let value = unescaped(inner, OtherEscapes::Wrong);
    let mut characters = value.chars();
    let only = characters.next()?;
    characters.next().is_none().then_some(Literal::Char(only))
}

/// What a `\` in a string becomes if it begins no escape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OtherEscapes {
    /// Anything: the lexer has reported it (LEX-16).
    Wrong,
    /// Itself, before the character after it, as in `regex"\w+"` (EXP-29).
    Kept,
}

/// Replaces escapes (LEX-16).
fn unescaped(text: &str, others: OtherEscapes) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('\\') {
        result.push_str(before);
        let mut characters = after.chars();
        let next = characters.next();
        rest = characters.as_str();
        match next {
            Some('n') => result.push('\n'),
            Some('r') => result.push('\r'),
            Some('t') => result.push('\t'),
            Some('u') => {
                let code = rest.strip_prefix('{').and_then(|rest| rest.split_once('}'));
                let parsed = code.and_then(|(digits, after)| {
                    let number = u32::from_str_radix(digits, 16).ok()?;
                    Some((char::from_u32(number)?, after))
                });
                if let Some((character, after)) = parsed {
                    result.push(character);
                    rest = after;
                } else {
                    result.push_str("\\u");
                }
            }
            Some(other) => {
                if others == OtherEscapes::Kept && !matches!(other, '\\' | '"' | '$') {
                    result.push('\\');
                }
                result.push(other);
            }
            None => result.push('\\'),
        }
    }
    result + rest
}

/// What is next to a piece of a string between `"""`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Neighbor {
    Quotes,
    Interpolation,
}

fn neighbor(element: Option<&SyntaxElement>) -> Neighbor {
    if element.is_some_and(|element| element.kind() == SyntaxKind::RawQuote) {
        Neighbor::Quotes
    } else {
        Neighbor::Interpolation
    }
}

/// The spaces before the closing `"""`.
fn closing_indentation(text: &str) -> String {
    let last_line = text.rsplit('\n').next().unwrap_or_default();
    let is_blank = last_line.chars().all(char::is_whitespace);
    if is_blank {
        last_line.to_owned()
    } else {
        String::new()
    }
}

/// Removes the line breaks next to the quotes and the indentation of every line (LEX-17).
fn raw_text(text: &str, indentation: &str, [before, after]: [Neighbor; 2]) -> String {
    let mut lines = text.split('\n').map(|line| line.trim_end_matches('\r'));
    let mut kept = Vec::new();
    // The first piece continues the line of the quotes or of the interpolation before it.
    let first = lines.next().unwrap_or_default();
    if before == Neighbor::Interpolation {
        kept.push(first);
    }
    for line in lines {
        kept.push(line.strip_prefix(indentation).unwrap_or(line.trim_start()));
    }
    if after == Neighbor::Quotes {
        kept.pop();
    }
    kept.join("\n").replace("$${", "${")
}

/// The number that `5.0.max(0.0)` begins with.
fn number_before_dot(expr: &ast::Expr) -> Option<ast::Literal> {
    let mut has_dot = false;
    let mut expr = expr.clone();
    loop {
        expr = if let ast::Expr::FieldExpr(field) = &expr {
            has_dot = true;
            field.value()?
        } else if let ast::Expr::CallExpr(call) = &expr {
            call.function()?
        } else if let ast::Expr::IndexExpr(index) = &expr {
            index.value()?
        } else if let ast::Expr::QuestionExpr(question) = &expr {
            question.value()?
        } else {
            break;
        };
    }
    let ast::Expr::Literal(literal) = expr else {
        return None;
    };
    let mut tokens = asterion_syntax::child_tokens(literal.syntax());
    let is_number =
        tokens.any(|token| matches!(token.kind(), SyntaxKind::Integer | SyntaxKind::Float));
    (has_dot && is_number).then_some(literal)
}

/// Parentheses before `start` and after `end`.
fn around(start: Location, end: Location) -> Vec<Edit> {
    let insert = |location, side, text: &str| Edit::Insert {
        location,
        side,
        text: text.to_owned(),
    };
    vec![
        insert(start, Edge::Before, "("),
        insert(end, Edge::After, ")"),
    ]
}

#[cfg(test)]
mod tests {
    use super::{Literal, Neighbor, OtherEscapes, character, integer, raw_text, unescaped};
    use crate::modules::names::Primitive;

    // [LEX-12]
    #[test]
    fn integers_have_bases_and_suffixes() {
        let value = |text| match integer(text) {
            Some(Literal::Integer { value, suffix }) => Some((value, suffix)),
            _ => None,
        };
        assert_eq!(value("1_000"), Some((1000, None)));
        assert_eq!(value("0xFF_u8"), Some((255, Some(Primitive::U8))));
        assert_eq!(value("0b101"), Some((5, None)));
        assert_eq!(value("0o17i64"), Some((15, Some(Primitive::I64))));
        assert_eq!(value("18446744073709551615"), Some((u64::MAX, None)));
        assert_eq!(value("18446744073709551616"), None);
    }

    // [LEX-15], [LEX-16]
    #[test]
    fn escapes_are_replaced() {
        let text = r#"a\n\t\\n\"\$\u{1F600}b"#;
        for others in [OtherEscapes::Wrong, OtherEscapes::Kept] {
            assert_eq!(unescaped(text, others), "a\n\t\\n\"$😀b");
        }
        assert_eq!(character(r"'\''"), Some(Literal::Char('\'')));
        assert_eq!(character("'å'"), Some(Literal::Char('å')));
    }

    // [EXP-29]
    #[test]
    fn a_template_keeps_a_backslash_that_begins_no_escape() {
        let kept = |text| unescaped(text, OtherEscapes::Kept);
        assert_eq!(kept(r"\w+@\d\.\u00e9\'\é\"), r"\w+@\d\.\u00e9\'\é\");
        assert_eq!(kept(r"\\w\\\w\\$\$"), r"\w\\w\$$");
    }

    // [LEX-17]
    #[test]
    fn raw_strings_lose_their_indentation() {
        let whole = [Neighbor::Quotes; 2];
        let text = raw_text("\n    one\n      two \\n\n\n    $${x}\n    ", "    ", whole);
        assert_eq!(text, "one\n  two \\n\n\n${x}");
    }
}
