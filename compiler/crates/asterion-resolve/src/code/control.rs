//! Blocks, branches, loops, and handlers (sections 1, 4, and 5 of the expressions chapter).

use std::mem;

use asterion_diag::Report;
use asterion_span::NodeId;
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxKind;
use asterion_syntax::ast::{self, AstNode};

use crate::code::body::{BodyLowering, Surrounding};
use crate::code::expressions;
use crate::code::operators::BinaryOperator;
use crate::code::pattern_tree::Pattern;
use crate::code::tree::{Arm, Clause, Expr, ExprId, Mutability, ReturnClause, Statement};

/// What an assignment calculates before it (EXP-54). One with `=` does not calculate.
const ASSIGNING: &[(SyntaxKind, BinaryOperator)] = &[
    (SyntaxKind::PlusEq, BinaryOperator::Add),
    (SyntaxKind::MinusEq, BinaryOperator::Subtract),
    (SyntaxKind::StarEq, BinaryOperator::Multiply),
    (SyntaxKind::SlashEq, BinaryOperator::Divide),
    (SyntaxKind::PercentEq, BinaryOperator::Remainder),
];

impl BodyLowering<'_> {
    pub(crate) fn control(&mut self, expr: &ast::Expr, node: NodeId) -> Expr {
        match expr {
            ast::Expr::IfExpr(if_expr) => self.if_expr(if_expr, node),
            ast::Expr::MatchExpr(match_expr) => {
                let value = self.optional_expr(match_expr.value().as_ref(), node);
                let arms = match_expr.arms().into_iter().flat_map(|list| list.arms());
                Expr::Match {
                    value,
                    arms: arms.map(|arm| self.arm(&arm)).collect(),
                }
            }
            ast::Expr::HandleExpr(handle) => self.handle(handle, node),
            ast::Expr::ForExpr(for_expr) => {
                let items = self.optional_expr(for_expr.items().as_ref(), node);
                let annotation = for_expr.annotation().map(|ty| self.base.ty(&ty));
                self.inside(Surrounding::Loop, |this| Expr::For {
                    pattern: this.pattern(for_expr.pattern().as_ref(), node),
                    annotation,
                    items,
                    body: this.optional_block(for_expr.body().as_ref(), node),
                })
            }
            ast::Expr::WhileExpr(while_expr) => self.while_expr(while_expr, node),
            ast::Expr::ReturnExpr(return_expr) => {
                let value = return_expr.value().map(|value| self.expr(&value));
                self.return_(value, node)
            }
            ast::Expr::BreakExpr(_) => self.jump(Expr::Break, "break", node),
            ast::Expr::ContinueExpr(_) => self.jump(Expr::Continue, "continue", node),
            ast::Expr::Literal(_)
            | ast::Expr::StringLit(_)
            | ast::Expr::TemplateExpr(_)
            | ast::Expr::NameExpr(_)
            | ast::Expr::ParenExpr(_)
            | ast::Expr::TupleExpr(_)
            | ast::Expr::ArrayExpr(_)
            | ast::Expr::RecordExpr(_)
            | ast::Expr::UpdateExpr(_)
            | ast::Expr::Block(_)
            | ast::Expr::ClosureExpr(_)
            | ast::Expr::PipeExpr(_)
            | ast::Expr::BinaryExpr(_)
            | ast::Expr::UnaryExpr(_)
            | ast::Expr::FieldExpr(_)
            | ast::Expr::NamedFieldExpr(_)
            | ast::Expr::CallExpr(_)
            | ast::Expr::IndexExpr(_)
            | ast::Expr::QuestionExpr(_) => Expr::Error(self.base.missing(node)),
        }
    }

    pub(crate) fn block(&mut self, block: &ast::Block) -> ExprId {
        let node = self.node(block);
        let statements: Vec<_> = block.statements().collect();
        let content = self.scoped(|this| {
            let mut content = this.statements(&statements);
            // The code at the end was not understood, so nobody knows whether it has a value.
            if let Expr::Block { value, statements } = &mut content
                && ends_with_error(block)
            {
                let mut all = mem::take(statements).into_vec();
                all.extend(value.take().map(Statement::Expression));
                *statements = all.into();
                let error = this.base.missing(node);
                *value = Some(this.add(Expr::Error(error), node));
            }
            content
        });
        self.add(content, node)
    }

    /// Resolves statements and the value at their end. From a `with` on, the statements are one
    /// call (EXP-51).
    pub(crate) fn statements(&mut self, statements: &[ast::Statement]) -> Expr {
        let mut lowered = Vec::new();
        for (position, statement) in statements.iter().enumerate() {
            if let ast::Statement::WithStmt(with) = statement {
                let rest = statements.get(position + 1..).unwrap_or_default();
                lowered.push(Statement::Expression(self.with(with, rest)));
                break;
            }
            lowered.push(self.statement(statement));
        }
        // An assignment at the end is a statement and not the value (EXP-02).
        let value = match lowered.last() {
            Some(Statement::Expression(last)) => {
                let last = *last;
                let is_assignment = matches!(self.expressions[last].content, Expr::Assign { .. });
                (!is_assignment).then(|| {
                    lowered.pop();
                    last
                })
            }
            _ => None,
        };
        Expr::Block {
            statements: lowered.into(),
            value,
        }
    }

    fn statement(&mut self, statement: &ast::Statement) -> Statement {
        let node = self.node(statement);
        match statement {
            ast::Statement::LetStmt(statement) => {
                // The value and the block after `else` cannot use the variables of the pattern.
                let value = self.optional_expr(statement.value().as_ref(), node);
                let let_else = statement.let_else();
                let otherwise =
                    let_else.map(|let_else| self.optional_block(let_else.block().as_ref(), node));
                let annotation = statement.annotation().map(|ty| self.base.ty(&ty));
                let pattern = statement.pattern();
                let mutability = match statement.mutable() {
                    Some(_) => Mutability::Mutable,
                    None => Mutability::Fixed,
                };
                Statement::Let {
                    pattern: self.pattern_with(pattern.as_ref(), node, mutability),
                    annotation,
                    value,
                    otherwise,
                }
            }
            ast::Statement::DeferStmt(defer) => {
                Statement::Defer(self.inside(Surrounding::Defer, |this| {
                    this.optional_expr(defer.value().as_ref(), node)
                }))
            }
            // `statements` passes the rest of the block, so this one is the last.
            ast::Statement::WithStmt(with) => Statement::Expression(self.with(with, &[])),
            ast::Statement::Assignment(assignment) => {
                Statement::Expression(self.assignment(assignment))
            }
            ast::Statement::ExprStmt(statement) => {
                Statement::Expression(self.optional_expr(statement.value().as_ref(), node))
            }
        }
    }

    fn assignment(&mut self, assignment: &ast::Assignment) -> ExprId {
        let node = self.node(assignment);
        let count = self.used.len();
        let place = self.optional_expr(assignment.place().as_ref(), node);
        // A variable that only gets values is not used (ARC-21).
        if let Expr::Local(local) = self.expressions[place].content {
            self.written.insert(local);
            if self.used.len() > count {
                self.used.remove(&local);
            }
        }
        let operator = expressions::operator(assignment, ASSIGNING);
        let left = operator.map(|_| self.add(Expr::Current(place), self.expressions[place].node));
        let mut value = self.optional_expr(assignment.value().as_ref(), node);
        if let (Some(operator), Some(left)) = (operator, left) {
            let right = value;
            let calculated = Expr::Binary {
                operator,
                left,
                right,
            };
            value = self.add(calculated, node);
        }
        self.add(Expr::Assign { place, value }, node)
    }

    /// The body of a closure, match arm, or clause (GRM-10).
    pub(crate) fn value_or_assignment(
        &mut self,
        value: Option<&ast::Expr>,
        assignment: Option<&ast::Assignment>,
        parent: NodeId,
    ) -> ExprId {
        match assignment {
            Some(assignment) => self.assignment(assignment),
            None => self.optional_expr(value, parent),
        }
    }

    fn if_expr(&mut self, if_expr: &ast::IfExpr, node: NodeId) -> Expr {
        let Some(condition) = if_expr.let_condition() else {
            return Expr::If {
                condition: self.optional_expr(if_expr.condition().as_ref(), node),
                then: self.optional_block(if_expr.then_block().as_ref(), node),
                otherwise: self.otherwise(if_expr),
            };
        };
        let value = self.optional_expr(condition.value().as_ref(), node);
        let (pattern, then) = self.scoped(|this| {
            let pattern = this.pattern(condition.pattern().as_ref(), node);
            let then = this.optional_block(if_expr.then_block().as_ref(), node);
            (pattern, then)
        });
        Expr::IfLet {
            pattern,
            value,
            then,
            otherwise: self.otherwise(if_expr),
        }
    }

    fn otherwise(&mut self, if_expr: &ast::IfExpr) -> Option<ExprId> {
        if let Some(next) = if_expr.else_if() {
            let node = self.node(&next);
            let content = self.if_expr(&next, node);
            return Some(self.add(content, node));
        }
        if_expr.else_block().map(|block| self.block(&block))
    }

    fn arm(&mut self, arm: &ast::MatchArm) -> Arm {
        let node = self.node(arm);
        self.scoped(|this| {
            let pattern = this.pattern(arm.pattern().as_ref(), node);
            let guard = arm.guard();
            let guard = guard.map(|guard| this.optional_expr(guard.condition().as_ref(), node));
            let assignment = arm.assignment();
            Arm {
                pattern,
                guard,
                value: this.value_or_assignment(arm.body().as_ref(), assignment.as_ref(), node),
            }
        })
    }

    fn while_expr(&mut self, while_expr: &ast::WhileExpr, node: NodeId) -> Expr {
        let Some(condition) = while_expr.let_condition() else {
            let condition = self.optional_expr(while_expr.condition().as_ref(), node);
            let body = self.inside(Surrounding::Loop, |this| {
                this.optional_block(while_expr.body().as_ref(), node)
            });
            return Expr::While { condition, body };
        };
        let value = self.optional_expr(condition.value().as_ref(), node);
        self.inside(Surrounding::Loop, |this| Expr::WhileLet {
            pattern: this.pattern(condition.pattern().as_ref(), node),
            value,
            body: this.optional_block(while_expr.body().as_ref(), node),
        })
    }

    fn handle(&mut self, handle: &ast::HandleExpr, node: NodeId) -> Expr {
        let value = self.optional_expr(handle.body().as_ref(), node);
        let list = handle.clauses();
        let clauses = list.iter().flat_map(ast::ClauseList::clauses);
        let clauses = clauses.filter_map(|clause| self.clause(&clause)).collect();
        let on_return = list.and_then(|list| list.return_clause()).map(|clause| {
            self.inside(Surrounding::ReturnClause, |this| {
                let node = this.node(&clause);
                let pattern = this.pattern(clause.pattern().as_ref(), node);
                let assignment = clause.assignment();
                let body = clause.body();
                let value = this.value_or_assignment(body.as_ref(), assignment.as_ref(), node);
                ReturnClause { pattern, value }
            })
        });
        Expr::Handle {
            value,
            clauses,
            on_return,
        }
    }

    fn clause(&mut self, clause: &ast::Clause) -> Option<Clause> {
        let node = self.node(clause);
        let effect = match clause.effect() {
            Some(effect) => self.base.effect(&effect),
            None => Err(self.base.missing(node)),
        };
        self.inside(Surrounding::Clause, |this| {
            let params = clause.params().into_iter().flat_map(|list| list.patterns());
            let parameters = this.patterns(params.map(Some), node);
            let body = clause.body();
            let assignment = clause.assignment();
            let value = this.value_or_assignment(body.as_ref(), assignment.as_ref(), node);
            let operation = clause.operation()?;
            Some(Clause {
                effect,
                operation: this.base.symbol(&operation),
                parameters: parameters.into(),
                value,
                node: this.base.node(operation),
            })
        })
    }

    // [EXP-21], [EXP-22], [EXP-36], [EXP-50], [EXP-51]
    fn jump(&mut self, jump: Expr, word: &str, node: NodeId) -> Expr {
        let (rule, what) = match self.surroundings.last() {
            Some(Surrounding::Loop) => return jump,
            None | Some(Surrounding::Value) => (SpecRule::EXP_21, "can be used only in a loop"),
            Some(Surrounding::Closure) => (
                SpecRule::EXP_22,
                "cannot be used in a closure to leave a loop outside of it",
            ),
            Some(Surrounding::BlockAfterCall) => (
                SpecRule::EXP_50,
                "cannot be used in the block after a call to leave a loop outside of it, because \
                 the block is a function of its own",
            ),
            Some(Surrounding::With) => (
                SpecRule::EXP_51,
                "cannot be used after `with` to leave a loop outside of it, because the rest of \
                 the block is a function of its own",
            ),
            Some(Surrounding::Clause | Surrounding::ReturnClause) => {
                (SpecRule::EXP_22, "cannot be used in a clause of `handle`")
            }
            Some(Surrounding::Defer) => (SpecRule::EXP_36, "cannot be used in a `defer`"),
        };
        Expr::Error(self.base.error(rule, node, format!("`{word}` {what}")))
    }

    // [EXP-22], [EXP-36], [EXP-50], [EXP-51]
    fn return_(&mut self, value: Option<ExprId>, node: NodeId) -> Expr {
        let around = self.surroundings.iter().rev();
        let mut around = around.filter(|surrounding| **surrounding != Surrounding::Loop);
        let around = around.next();
        let (rule, problem) = match around {
            Some(Surrounding::Clause | Surrounding::ReturnClause) => {
                (SpecRule::EXP_22, "cannot be used in a clause of `handle`")
            }
            Some(Surrounding::Defer) => (SpecRule::EXP_36, "cannot be used in a `defer`"),
            Some(Surrounding::BlockAfterCall) => (
                SpecRule::EXP_50,
                "cannot be used in the block after a call, because the block is a function of its \
                 own; its last expression is its value",
            ),
            Some(Surrounding::With) => (
                SpecRule::EXP_51,
                "cannot be used after `with`, because the rest of the block is a function of its \
                 own; its last expression is its value",
            ),
            Some(Surrounding::Value) => (
                SpecRule::EXP_22,
                "can be used only in a function or a closure",
            ),
            Some(Surrounding::Closure | Surrounding::Loop) | None => return Expr::Return(value),
        };
        let mut report = Report::new(rule, self.base.place(node), format!("`return` {problem}"));
        if around == Some(&Surrounding::Clause) {
            report = report.note(
                "a clause ends with its last expression: write \
                 `if ... { resume(a) } else { ...; resume(b) }`, without `return`",
            );
        }
        let error = Expr::Error(self.base.diagnostics.error(report));
        let Some(value) = value else { return error };
        // The value may have mistakes of its own, but nothing says which type it needs here.
        let ignored = Statement::Let {
            pattern: self.add_pattern(Pattern::Wildcard, node),
            annotation: None,
            value,
            otherwise: None,
        };
        Expr::Block {
            statements: [ignored].into(),
            value: Some(self.add(error, node)),
        }
    }
}

/// Whether the last thing in a block, before its `}`, is code that the parser did not understand.
fn ends_with_error(block: &ast::Block) -> bool {
    let last = block.syntax().last_child();
    last.is_some_and(|last| last.kind() == SyntaxKind::Error)
}
