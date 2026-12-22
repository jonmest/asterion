//! Default values of parameters (EXP-08).

use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxKind;
use asterion_syntax::ast::{self, AstNode};

use crate::code::literals;
use crate::code::tree::Literal;
use crate::lowering::Lowering;
use crate::source_map::Parent;

/// The default value of a parameter, and where it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParameterDefault {
    /// The value.
    pub value: DefaultValue,
    /// Its place.
    pub node: NodeId,
}

/// What a default value can be (EXP-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultValue {
    /// A number, text, character, or `Bool`.
    Literal(Literal),
    /// A number with a minus sign in front of it.
    Negative(Literal),
    /// A variant without fields of the type of the parameter, by its name, as `Main`.
    Variant(Symbol),
    /// `[]`: an array or a list without elements.
    Empty,
    /// `caller`: the place of the call, as text.
    Caller,
}

/// The word for the place of the call.
const CALLER: &str = "caller";

impl Lowering<'_> {
    /// The default value after `=` in a parameter of a function of `parent`, if it can be one.
    pub(crate) fn default_value(
        &mut self,
        value: &ast::Expr,
        parent: &Parent,
    ) -> Option<ParameterDefault> {
        let node = self.node(value.syntax().clone());
        let refused = match parent {
            Parent::File | Parent::ExternBlock(_) => None,
            Parent::Trait(..) | Parent::Impl(..) | Parent::Derived(_) => Some(
                "a function of a trait or an implementation has no default values, because every \
                 implementation would have to give the same ones",
            ),
        };
        if let Some(message) = refused {
            self.error(SpecRule::EXP_08, node, message);
            return None;
        }
        let Some(found) = self.default_of(value) else {
            let message = "a default value is a literal such as `0` or `\"\"`, a variant without fields \
                           such as `None`, `[]`, or `caller`";
            self.error(SpecRule::EXP_08, node, message);
            return None;
        };
        Some(ParameterDefault { value: found, node })
    }

    fn default_of(&mut self, value: &ast::Expr) -> Option<DefaultValue> {
        let symbols = self.names.program.symbols;
        if let ast::Expr::Literal(literal) = value {
            let token = only_token(literal.syntax())?;
            return literals::token_literal(&token, symbols).map(DefaultValue::Literal);
        }
        if let ast::Expr::StringLit(text) = value {
            let text = literals::plain_text(text)?;
            return Some(DefaultValue::Literal(Literal::String(
                symbols.intern(&text),
            )));
        }
        if let ast::Expr::UnaryExpr(unary) = value {
            let is_minus = asterion_syntax::child_tokens(unary.syntax())
                .any(|token| token.kind() == SyntaxKind::Minus);
            let Some(ast::Expr::Literal(literal)) = unary.operand() else {
                return None;
            };
            let token = only_token(literal.syntax())?;
            let is_number = matches!(token.kind(), SyntaxKind::Integer | SyntaxKind::Float);
            let literal = literals::token_literal(&token, symbols)?;
            return (is_minus && is_number).then_some(DefaultValue::Negative(literal));
        }
        if let ast::Expr::ArrayExpr(array) = value {
            let is_empty = array.elements().next().is_none() && array.rest().is_none();
            return is_empty.then_some(DefaultValue::Empty);
        }
        let ast::Expr::NameExpr(name) = value else {
            return None;
        };
        let token = only_token(name.syntax())?;
        if token.kind() == SyntaxKind::UpperIdent {
            return Some(DefaultValue::Variant(self.symbol(&token)));
        }
        let is_caller = token.kind() == SyntaxKind::LowerIdent && token.text() == CALLER;
        is_caller.then_some(DefaultValue::Caller)
    }

    /// Reports a default value in an operation of an effect, which has none (EXP-08).
    pub(crate) fn refuse_defaults(&mut self, function: &ast::Fn) {
        let params = function.params();
        let defaults = params.iter().flat_map(ast::ParamList::params);
        let defaults: Vec<_> = defaults.filter_map(|param| param.default()).collect();
        for value in defaults {
            let node = self.node(value.syntax().clone());
            let message = "an operation of an effect has no default values, because its \
                           handlers get every argument";
            self.error(SpecRule::EXP_08, node, message);
        }
    }
}

/// The one token of a node without trivia, such as the name in a `NameExpr`.
fn only_token(node: &asterion_syntax::SyntaxNode) -> Option<asterion_syntax::SyntaxToken> {
    let mut tokens = asterion_syntax::child_tokens(node).filter(|token| !token.kind().is_trivia());
    let first = tokens.next()?;
    tokens.next().is_none().then_some(first)
}
