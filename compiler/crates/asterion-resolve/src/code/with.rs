//! `with`, which passes the rest of a block to a call (section 3 of the expressions chapter).

use asterion_diag::ErrorReported;
use asterion_span::NodeId;
use asterion_spec::SpecRule;
use asterion_syntax::ast;

use crate::code::body::{BodyLowering, Surrounding};
use crate::code::expressions;
use crate::code::gaps;
use crate::code::paths::Callee;
use crate::code::tree::{Argument, Closure, ClosureForm, Expr, ExprId};

/// The call after `with`, without the rest of the block.
struct Call {
    callee: Callee,
    arguments: Vec<Argument>,
    node: NodeId,
    /// The place of the `?` after it, if there is one.
    question: Option<NodeId>,
}

impl BodyLowering<'_> {
    /// Resolves `with x = f(a)` and the statements after it in its block, which mean
    /// `f(a, fn(x) { rest })` (EXP-51).
    pub(crate) fn with(&mut self, with: &ast::WithStmt, rest: &[ast::Statement]) -> ExprId {
        let node = self.node(with);
        let call = self.with_call(with, node);
        let closure = self.rest(with, rest, node);
        if rest.is_empty() {
            let message = "`with` passes the rest of its block to the call, but nothing follows it";
            let error = self.base.error(SpecRule::EXP_51, node, message);
            return self.add(Expr::Error(error), node);
        }
        match call {
            Ok(Call {
                callee,
                mut arguments,
                node: call_node,
                question,
            }) => {
                arguments.push(Argument {
                    label: None,
                    value: closure,
                    node,
                });
                let call = self.add(expressions::apply(callee, arguments), call_node);
                match question {
                    Some(node) => self.add(Expr::Question(call), node),
                    None => call,
                }
            }
            Err(error) => self.add(Expr::Error(error), node),
        }
    }

    /// The rest of the block as a closure, with the parameters before `=`.
    fn rest(&mut self, with: &ast::WithStmt, rest: &[ast::Statement], node: NodeId) -> ExprId {
        let params: Vec<_> = with.params().collect();
        let closure = self.inside(Surrounding::With, |this| {
            let parameters = this.closure_parameters(&params, node);
            let content = this.statements(rest);
            Closure {
                parameters,
                result: None,
                effects: None,
                value: this.add(content, node),
                form: ClosureForm::With,
            }
        });
        self.add(Expr::Closure(Box::new(closure)), node)
    }

    /// Resolves what follows `with`: a call, or the name of a function as before a block.
    fn with_call(&mut self, with: &ast::WithStmt, node: NodeId) -> Result<Call, ErrorReported> {
        let Some(value) = with.value() else {
            return Err(self.base.missing(node));
        };
        if let ast::Expr::QuestionExpr(question) = &value
            && let Some(called) = question.value()
        {
            let mut call = self.called_by_with(&called)?;
            call.question = Some(self.node(&value));
            return Ok(call);
        }
        self.called_by_with(&value)
    }

    /// The same for what is before the `?`, if there is one.
    fn called_by_with(&mut self, value: &ast::Expr) -> Result<Call, ErrorReported> {
        let value_node = self.node(value);
        let message = match value {
            ast::Expr::CallExpr(call) => return self.with_arguments(call, value_node),
            ast::Expr::NameExpr(_) | ast::Expr::FieldExpr(_) => {
                return Ok(Call {
                    callee: self.callee(value),
                    arguments: Vec::new(),
                    node: value_node,
                    question: None,
                });
            }
            ast::Expr::Literal(_)
            | ast::Expr::StringLit(_)
            | ast::Expr::TemplateExpr(_)
            | ast::Expr::HoleExpr(_)
            | ast::Expr::ParenExpr(_)
            | ast::Expr::TupleExpr(_)
            | ast::Expr::ArrayExpr(_)
            | ast::Expr::RecordExpr(_)
            | ast::Expr::UpdateExpr(_)
            | ast::Expr::Block(_)
            | ast::Expr::IfExpr(_)
            | ast::Expr::MatchExpr(_)
            | ast::Expr::HandleExpr(_)
            | ast::Expr::ForExpr(_)
            | ast::Expr::WhileExpr(_)
            | ast::Expr::ClosureExpr(_)
            | ast::Expr::ReturnExpr(_)
            | ast::Expr::BreakExpr(_)
            | ast::Expr::ContinueExpr(_)
            | ast::Expr::PipeExpr(_)
            | ast::Expr::BinaryExpr(_)
            | ast::Expr::UnaryExpr(_)
            | ast::Expr::NamedFieldExpr(_)
            | ast::Expr::IndexExpr(_)
            | ast::Expr::QuestionExpr(_) => {
                "`with` takes a call or the name of a function, as in `with f(a)` or `with f`"
            }
        };
        Err(self.base.error(SpecRule::EXP_51, value_node, message))
    }

    /// Resolves `f(a)` after `with`, to which the rest of the block is added.
    fn with_arguments(
        &mut self,
        call: &ast::CallExpr,
        node: NodeId,
    ) -> Result<Call, ErrorReported> {
        if call.block().is_some() {
            let message = "the call after `with` cannot have a block, because the rest of the block \
                           is its block";
            return Err(self.base.error(SpecRule::EXP_51, node, message));
        }
        let arguments: Vec<_> = call
            .arguments()
            .into_iter()
            .flat_map(|list| list.arguments())
            .collect();
        if arguments.is_empty() {
            let message = "leave out the empty `()`, because `with f` says the same as `with f()`";
            self.base.error(SpecRule::EXP_51, node, message);
        }
        if let Some(gap) = gaps::gaps(call).next() {
            let message =
                "`with` makes this call at once, so no argument can be left open with `_`";
            let gap = self.node(&gap);
            return Err(self.base.error(SpecRule::EXP_51, gap, message));
        }
        Ok(Call {
            callee: self.callee_of(call, node),
            arguments: self.arguments(arguments.into_iter(), None),
            node,
            question: None,
        })
    }
}
