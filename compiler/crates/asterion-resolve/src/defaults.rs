//! Default values of parameters (EXP-08, EXP-65).

use asterion_diag::{ErrorReported, Report};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::code::literals;
use crate::code::tree::Literal;
use crate::lowering::Lowering;
use crate::modules::module_scope;
use crate::modules::names::Definition;
use crate::source_map::Parent;

/// The default value of a parameter, and where it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParameterDefault {
    /// The value.
    pub value: DefaultValue,
    /// Its place.
    pub node: NodeId,
    /// The place of the name in it, if it has one.
    pub name: Option<NodeId>,
}

/// What a default value can be (EXP-08, EXP-65).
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
    /// The name of a top-level `let`.
    Constant(ItemId),
    /// `duration"5s"`: a text without values, and the function that its tag names.
    Tagged {
        /// The function.
        tag: ItemId,
        /// The text.
        text: Symbol,
    },
    /// `caller`: the place of the call, as text.
    Caller,
}

/// A value behind a name, or a text with a tag.
struct Named {
    value: DefaultValue,
    /// The name or the tag.
    name: SyntaxToken,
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
        if let Some(found) = self.default_of(value) {
            let name = matches!(found, DefaultValue::Variant(_)).then_some(node);
            return Some(ParameterDefault {
                value: found,
                node,
                name,
            });
        }
        match self.named_default(value) {
            Ok(Some(Named { value, name })) => {
                let name = Some(self.node(name));
                return Some(ParameterDefault { value, node, name });
            }
            Ok(None) => {}
            // The name was reported.
            Err(_) => return None,
        }
        let message = "a default value is a literal such as `0`, a text with a tag such as \
                       `date\"2027-01-31\"`, a variant without fields such as `None`, `[]`, `caller`, or \
                       the name of a top-level `let`";
        let report = Report::new(SpecRule::EXP_65, self.place(node), message);
        let advice = "give any other value a name of its own, as in `let usual: Limits = ...`, and write \
                      that name here";
        self.diagnostics.error(report.note(advice));
        None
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

    /// The value behind a name, or a text with a tag.
    // [EXP-65]
    fn named_default(&mut self, value: &ast::Expr) -> Result<Option<Named>, ErrorReported> {
        if let ast::Expr::TemplateExpr(template) = value {
            let (Some(name), Some(text)) = (template.tag(), template.text()) else {
                return Ok(None);
            };
            let Some(text) = literals::plain_text_for_tag(&text) else {
                return Ok(None);
            };
            // `regex"..."` after `import std/regex` is `regex.regex"..."`.
            let is_module = matches!(self.find(&name), Some(Definition::Module(_)));
            let module = is_module.then_some(&name);
            let Definition::Function(tag) = self.definition(module, &name)? else {
                return Ok(None);
            };
            self.check_shown(tag, &name);
            let text = self.names.program.symbols.intern(&text);
            let value = DefaultValue::Tagged { tag, text };
            return Ok(Some(Named { value, name }));
        }
        let (module, name) = if let ast::Expr::NameExpr(name) = value {
            (None, only_token(name.syntax()))
        } else if let ast::Expr::FieldExpr(field) = value
            && let Some(ast::Expr::NameExpr(module)) = field.value()
        {
            let mut parts = asterion_syntax::child_tokens(field.syntax())
                .filter(|token| !token.kind().is_trivia());
            (only_token(module.syntax()), parts.nth(1))
        } else {
            return Ok(None);
        };
        let is_name = |token: &SyntaxToken| token.kind() == SyntaxKind::LowerIdent;
        let Some(name) = name.filter(is_name) else {
            return Ok(None);
        };
        if let Some(module) = &module
            && !matches!(self.find(module), Some(Definition::Module(_)))
        {
            return if is_parameter(module) {
                Err(self.other_parameter(module))
            } else {
                Ok(None)
            };
        }
        let Definition::Const(item) = self.definition(module.as_ref(), &name)? else {
            return Ok(None);
        };
        self.check_shown(item, &name);
        let value = DefaultValue::Constant(item);
        Ok(Some(Named { value, name }))
    }

    /// Reports a name in a default value that not all who see the function can look up.
    fn check_shown(&mut self, item: ItemId, name: &SyntaxToken) {
        if let Some(declared) = self.names.program.item(item) {
            self.check_audience(declared, name);
        }
    }

    /// What `name` or `module.name` stands for.
    fn definition(
        &mut self,
        module: Option<&SyntaxToken>,
        name: &SyntaxToken,
    ) -> Result<Definition, ErrorReported> {
        if let Some(module) = module {
            return self.item_of(module, name).map(module_scope::definition);
        }
        match self.find(name) {
            Some(Definition::Error(error)) => Err(error),
            Some(found) => Ok(found),
            None if is_parameter(name) => Err(self.other_parameter(name)),
            None => Err(self.unknown(name, "name", &[])),
        }
    }

    fn other_parameter(&mut self, name: &SyntaxToken) -> ErrorReported {
        let message = format!(
            "`{}` is a parameter, and a default value cannot use another one",
            name.text()
        );
        let node = self.node(name.clone());
        self.error(SpecRule::EXP_65, node, message)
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

/// Whether the function around a default value has a parameter with this name.
fn is_parameter(name: &SyntaxToken) -> bool {
    let mut around = name.parent_ancestors();
    let list = around.find_map(ast::ParamList::cast);
    let mut parameters = list.iter().flat_map(ast::ParamList::params);
    parameters.any(|one| one.name().is_some_and(|own| own.text() == name.text()))
}

/// The one token of a node without trivia, such as the name in a `NameExpr`.
fn only_token(node: &asterion_syntax::SyntaxNode) -> Option<SyntaxToken> {
    let mut tokens = asterion_syntax::child_tokens(node).filter(|token| !token.kind().is_trivia());
    let first = tokens.next()?;
    tokens.next().is_none().then_some(first)
}
