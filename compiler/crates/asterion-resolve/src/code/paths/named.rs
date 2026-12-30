//! Fields by their names, as `.title` and `.pool.size` (EXP-67).
//!
//! `.pool.size` is written out as the call that a person cannot write, because the function is private:
//!
//! ```text
//! field.made("pool.size", fn(record) record.pool.size, fn(record, value) {
//!   { ..record, pool: { ..record.pool, size: value } }
//! })
//! ```

use asterion_span::NodeId;
use asterion_spec::SpecRule;
use asterion_spec::library::names;
use asterion_syntax::SyntaxKind;
use asterion_syntax::ast::{self, AstNode};

use crate::code::body::BodyLowering;
use crate::code::pattern_tree::Pattern;
use crate::code::tree::{
    Argument, Closure, ClosureForm, ClosureParameter, Expr, ExprId, FieldValue, Literal, LocalId,
    NamedField, NamedPart,
};
use crate::derive::signature;

impl BodyLowering<'_> {
    pub(crate) fn named_field(&mut self, named: &ast::NamedFieldExpr, node: NodeId) -> ExprId {
        let tokens: Vec<_> = named.names().collect();
        let mut parts = Vec::new();
        for token in tokens {
            parts.push(NamedPart {
                name: self.base.symbol(&token),
                node: self.base.node(token),
            });
        }
        let dots = asterion_syntax::child_tokens(named.syntax());
        let dots = dots.filter(|token| token.kind() == SyntaxKind::Dot).count();
        // While somebody writes `.` or `.pool.`, the editor asks which names can follow.
        let missing = (parts.len() < dots).then(|| self.base.missing(node));
        let made = signature::declared_in(&self.base.names, names::FIELD_MADE);
        let value = made.filter(|_| missing.is_none()).map(|made| {
            let path = self.path_of(&parts, node);
            let get = self.reads(&parts, node);
            let set = self.replaces(&parts, node);
            let function = self.add(Expr::Function(made), node);
            let arguments = [path, get, set].map(|value| Argument {
                label: None,
                value,
                node,
            });
            let arguments = arguments.into();
            self.add(
                Expr::Call {
                    function,
                    arguments,
                },
                node,
            )
        });
        let parts = parts.into();
        let named = NamedField {
            parts,
            missing,
            value,
        };
        self.add(Expr::NamedField(named), node)
    }

    /// Reports `.title.trim()`, where no value stands before the first dot.
    pub(crate) fn call_of_named_field(
        &mut self,
        named: &ast::NamedFieldExpr,
        call: &ast::CallExpr,
        node: NodeId,
    ) -> ExprId {
        let written = named.syntax().text();
        let whole = call.syntax().text();
        let shown = if whole.contains_char('\n') {
            format!("fn(value) value{written}(...)")
        } else {
            format!("fn(value) value{whole}")
        };
        let message = format!(
            "`{written}` names a field, and there is no value before its first dot on which something \
             could be called; a function that does it is `{shown}`"
        );
        let error = self.base.error(SpecRule::EXP_67, node, message);
        self.add(Expr::Error(error), node)
    }

    /// `"pool.size"`
    fn path_of(&mut self, parts: &[NamedPart], node: NodeId) -> ExprId {
        let names: Vec<_> = parts.iter().map(|part| self.base.text(part.name)).collect();
        let path = self.base.names.program.symbols.intern(&names.join("."));
        self.add(Expr::Literal(Literal::String(path)), node)
    }

    /// `fn(record) record.pool.size`
    fn reads(&mut self, parts: &[NamedPart], node: NodeId) -> ExprId {
        let record = self.unnamed(node);
        let value = self.add(Expr::Local(record), node);
        let value = self.inside_of(value, parts);
        self.closure_of(&[record], value, node)
    }

    /// `fn(record, value) { ..record, pool: { ..record.pool, size: value } }`
    fn replaces(&mut self, parts: &[NamedPart], node: NodeId) -> ExprId {
        let (record, new) = (self.unnamed(node), self.unnamed(node));
        let mut value = self.add(Expr::Local(new), node);
        for (count, part) in parts.iter().enumerate().rev() {
            let around = parts.get(..count).unwrap_or_default();
            let base = self.add(Expr::Local(record), node);
            let base = self.inside_of(base, around);
            let field = FieldValue {
                name: part.name,
                value,
                node: part.node,
            };
            let fields = [field].into();
            value = self.add(Expr::Update { base, fields }, node);
        }
        self.closure_of(&[record, new], value, node)
    }

    fn inside_of(&mut self, value: ExprId, parts: &[NamedPart]) -> ExprId {
        parts.iter().fold(value, |value, part| {
            let name = part.name;
            self.add(Expr::Field { value, name }, part.node)
        })
    }

    fn closure_of(&mut self, parameters: &[LocalId], value: ExprId, node: NodeId) -> ExprId {
        let parameters = parameters.iter().map(|parameter| ClosureParameter {
            pattern: self.add_pattern(Pattern::Variable(*parameter, None), node),
            annotation: None,
        });
        let closure = Closure {
            parameters: parameters.collect(),
            result: None,
            effects: None,
            value,
            form: ClosureForm::Fn,
        };
        self.add(Expr::Closure(Box::new(closure)), node)
    }
}
