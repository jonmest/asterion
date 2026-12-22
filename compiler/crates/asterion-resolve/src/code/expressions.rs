//! Expressions without control flow (sections 3 and 6 of the expressions chapter).

use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::code::body::{BodyLowering, Surrounding};
use crate::code::paths::{Callee, Segment};
use crate::code::pattern_tree::Pattern;
use crate::code::tree::{
    Argument, BinaryOperator, Closure, ClosureForm, ClosureParameter, Expr, ExprId, FieldValue,
    Local, Mutability, Statement, UnaryOperator,
};
use crate::types::Row;

const BINARY: &[(SyntaxKind, BinaryOperator)] = &[
    (SyntaxKind::PipePipe, BinaryOperator::Or),
    (SyntaxKind::AmpAmp, BinaryOperator::And),
    (SyntaxKind::EqEq, BinaryOperator::Equal),
    (SyntaxKind::BangEq, BinaryOperator::NotEqual),
    (SyntaxKind::Lt, BinaryOperator::Less),
    (SyntaxKind::LtEq, BinaryOperator::LessOrEqual),
    (SyntaxKind::Gt, BinaryOperator::Greater),
    (SyntaxKind::GtEq, BinaryOperator::GreaterOrEqual),
    (SyntaxKind::DotDot, BinaryOperator::Range),
    (SyntaxKind::DotDotEq, BinaryOperator::RangeInclusive),
    (SyntaxKind::Plus, BinaryOperator::Add),
    (SyntaxKind::Minus, BinaryOperator::Subtract),
    (SyntaxKind::Star, BinaryOperator::Multiply),
    (SyntaxKind::Slash, BinaryOperator::Divide),
    (SyntaxKind::Percent, BinaryOperator::Remainder),
];

const UNARY: &[(SyntaxKind, UnaryOperator)] = &[
    (SyntaxKind::Minus, UnaryOperator::Negate),
    (SyntaxKind::Bang, UnaryOperator::Not),
];

/// The operator of `node`, which is one of its own tokens.
pub(crate) fn operator<T: Copy>(node: &impl AstNode, table: &[(SyntaxKind, T)]) -> Option<T> {
    asterion_syntax::child_tokens(node.syntax()).find_map(|token| {
        let found = table.iter().find(|(kind, _)| *kind == token.kind());
        found.map(|(_, operator)| *operator)
    })
}

impl BodyLowering<'_> {
    pub(crate) fn expr(&mut self, expr: &ast::Expr) -> ExprId {
        let node = self.node(expr);
        let content = match expr {
            ast::Expr::ParenExpr(inner) => {
                return self.optional_expr(inner.inner().as_ref(), node);
            }
            ast::Expr::PipeExpr(pipe) => return self.pipe(pipe, node),
            ast::Expr::Block(block) => return self.block(block),
            ast::Expr::NameExpr(_) | ast::Expr::FieldExpr(_) => {
                return self.name_or_field(expr, node);
            }
            ast::Expr::Literal(literal) => self.literal_token(literal, node),
            ast::Expr::StringLit(text) => self.string(text),
            ast::Expr::TemplateExpr(template) => self.template(template, node),
            ast::Expr::HoleExpr(hole) => {
                Expr::Hole(hole.name().map(|name| self.base.symbol(&name)))
            }
            ast::Expr::TupleExpr(tuple) => Expr::Tuple(self.all(tuple.elements())),
            ast::Expr::ArrayExpr(array) => Expr::List {
                elements: self.all(array.elements()),
                rest: array
                    .rest()
                    .map(|rest| self.optional_expr(rest.value().as_ref(), node)),
            },
            ast::Expr::RecordExpr(record) => self.record(record, node),
            ast::Expr::UpdateExpr(update) => Expr::Update {
                base: self.optional_expr(update.base().as_ref(), node),
                fields: self.fields(update.fields()),
            },
            ast::Expr::CallExpr(call) => return self.call(call, node),
            ast::Expr::ClosureExpr(closure) => self.closure(closure, node),
            ast::Expr::BinaryExpr(binary) => self.binary(binary, node),
            ast::Expr::UnaryExpr(unary) => self.unary(unary, node),
            ast::Expr::IndexExpr(index) => Expr::Index {
                value: self.optional_expr(index.value().as_ref(), node),
                position: self.optional_expr(index.index().as_ref(), node),
            },
            ast::Expr::QuestionExpr(question) => {
                Expr::Question(self.optional_expr(question.value().as_ref(), node))
            }
            ast::Expr::TryExpr(attempt) => {
                Expr::Try(self.optional_expr(attempt.value().as_ref(), node))
            }
            ast::Expr::IfExpr(_)
            | ast::Expr::MatchExpr(_)
            | ast::Expr::HandleExpr(_)
            | ast::Expr::ForExpr(_)
            | ast::Expr::WhileExpr(_)
            | ast::Expr::ReturnExpr(_)
            | ast::Expr::BreakExpr(_)
            | ast::Expr::ContinueExpr(_) => self.control(expr, node),
        };
        self.add(content, node)
    }

    fn all(&mut self, expressions: impl Iterator<Item = ast::Expr>) -> Box<[ExprId]> {
        expressions.map(|expr| self.expr(&expr)).collect()
    }

    fn record(&mut self, record: &ast::RecordExpr, node: NodeId) -> Expr {
        let list = record.fields();
        let mut children = list.iter().flat_map(|list| list.syntax().children());
        let is_broken = children.any(|child| child.kind() == SyntaxKind::Error);
        let fields = list.into_iter().flat_map(|list| list.fields());
        let fields = self.fields(fields);
        if is_broken {
            return Expr::Error(self.base.missing(node));
        }
        let segments = record.name().and_then(|name| self.segments(&name));
        let Some(segments) = segments else {
            return Expr::Error(self.base.missing(node));
        };
        let words: Vec<_> = segments.into_iter().map(|segment| segment.token).collect();
        match self.constructor(&words) {
            Ok(constructor) => Expr::Record {
                constructor,
                fields,
            },
            Err(error) => Expr::Error(error),
        }
    }

    fn fields(&mut self, fields: impl Iterator<Item = ast::RecordExprField>) -> Box<[FieldValue]> {
        let fields: Vec<_> = fields.collect();
        let names = fields.iter().filter_map(ast::RecordExprField::name);
        self.base.check_unique("fields", names);
        let mut lowered = Vec::new();
        for field in fields {
            let Some(name) = field.name() else { continue };
            let value = match field.value() {
                Some(value) => self.expr(&value),
                None => self.punned(&name),
            };
            lowered.push(FieldValue {
                name: self.base.symbol(&name),
                value,
                node: self.base.node(name),
            });
        }
        lowered.into()
    }

    /// The value of `total` in `Order { total }` or `f(total:)`.
    fn punned(&mut self, name: &SyntaxToken) -> ExprId {
        let node = self.base.node(name.clone());
        self.path(&[Segment {
            token: name.clone(),
            node,
        }])
    }

    fn call(&mut self, call: &ast::CallExpr, node: NodeId) -> ExprId {
        let callee = match call.function() {
            Some(function) => self.callee(&function),
            None => Callee::Value(self.optional_expr(None, node)),
        };
        let arguments = call.arguments();
        let arguments = arguments.into_iter().flat_map(|list| list.arguments());
        let mut arguments = self.arguments(arguments, None);
        if let Some(block) = call.block() {
            arguments.push(self.block_after_call(&block));
        }
        self.add(apply(callee, arguments), node)
    }

    /// Turns the block in `f(a) { b }` into the last argument, `fn() { b }` (EXP-50).
    fn block_after_call(&mut self, block: &ast::BlockArg) -> Argument {
        let node = self.node(block);
        let closure = self.inside(Surrounding::BlockAfterCall, |this| Closure {
            parameters: Vec::new(),
            result: None,
            effects: None,
            value: this.optional_block(block.body().as_ref(), node),
            form: ClosureForm::BlockAfterCall,
        });
        Argument {
            label: None,
            value: self.add(Expr::Closure(Box::new(closure)), node),
            node,
        }
    }

    /// Resolves arguments. `placeholder` is the value that `_` stands for.
    pub(crate) fn arguments(
        &mut self,
        arguments: impl Iterator<Item = ast::Arg>,
        placeholder: Option<ExprId>,
    ) -> Vec<Argument> {
        let mut lowered: Vec<Argument> = Vec::new();
        for argument in arguments {
            let node = self.node(&argument);
            let label = argument.name();
            let value = if argument.placeholder().is_some() {
                placeholder.unwrap_or_else(|| self.optional_expr(None, node))
            } else if let (None, Some(name)) = (argument.value(), &label) {
                self.punned(name)
            } else {
                self.optional_expr(argument.value().as_ref(), node)
            };
            let follows_label = lowered.last().is_some_and(|last| last.label.is_some());
            if label.is_none() && follows_label {
                let message = "after an argument with a name, all others need one too";
                self.base.error(SpecRule::EXP_08, node, message);
            }
            lowered.push(Argument {
                label: label.map(|name| self.base.symbol(&name)),
                value,
                node,
            });
        }
        self.check_labels(&lowered);
        lowered
    }

    // [EXP-08]
    fn check_labels(&mut self, arguments: &[Argument]) {
        let mut seen: Vec<Symbol> = Vec::new();
        for argument in arguments {
            let Some(label) = argument.label else {
                continue;
            };
            if seen.contains(&label) {
                let message = format!("`{}` is given twice", self.base.text(label));
                self.base.error(SpecRule::EXP_08, argument.node, message);
            }
            seen.push(label);
        }
    }

    /// Turns `a |> f(b)` into `f(a, b)` (EXP-10). With `_`, the value is kept in a variable first,
    /// so that it is still computed before the other arguments (EXP-03).
    fn pipe(&mut self, pipe: &ast::PipeExpr, node: NodeId) -> ExprId {
        let value = self.optional_expr(pipe.value().as_ref(), node);
        let Some(stage) = pipe.stage() else {
            return self.optional_expr(None, node);
        };
        let stage_node = self.node(&stage);
        let names = asterion_syntax::child_tokens(stage.syntax()).filter(|token| {
            matches!(
                token.kind(),
                SyntaxKind::LowerIdent | SyntaxKind::UpperIdent | SyntaxKind::SelfTypeKw
            )
        });
        let mut segments = Vec::new();
        for token in names {
            let node = self.base.node(token.clone());
            segments.push(Segment { token, node });
        }
        let callee = self.path_callee(&segments);
        let arguments = || {
            let list = stage.arguments().into_iter();
            list.flat_map(|list| list.arguments())
        };
        let count = arguments()
            .filter(|argument| argument.placeholder().is_some())
            .count();
        if count == 0 {
            let first = Argument {
                label: None,
                value,
                node: self.expressions[value].node,
            };
            let mut all = vec![first];
            all.extend(self.arguments(arguments(), None));
            return self.add(apply(callee, all), node);
        }
        if count > 1 {
            let message = "`_` can be used only once in a call";
            self.base.error(SpecRule::EXP_11, stage_node, message);
        }
        self.pipe_to_placeholder(callee, value, node, arguments())
    }

    fn pipe_to_placeholder(
        &mut self,
        callee: Callee,
        value: ExprId,
        node: NodeId,
        arguments: impl Iterator<Item = ast::Arg>,
    ) -> ExprId {
        let value_node = self.expressions[value].node;
        let local = self.locals.alloc(Local {
            name: self.base.names.program.symbols.intern("_"),
            mutability: Mutability::Fixed,
            node: value_node,
        });
        let pattern = self.add_pattern(Pattern::Variable(local, None), value_node);
        let placeholder = self.add(Expr::Local(local), value_node);
        let arguments = self.arguments(arguments, Some(placeholder));
        let call = self.add(apply(callee, arguments), node);
        let statement = Statement::Let {
            pattern,
            annotation: None,
            value,
            otherwise: None,
        };
        let block = Expr::Block {
            statements: Box::new([statement]),
            value: Some(call),
        };
        self.add(block, node)
    }

    fn closure(&mut self, closure: &ast::ClosureExpr, node: NodeId) -> Expr {
        let params = closure.params().into_iter().flat_map(|list| list.params());
        let params: Vec<_> = params.collect();
        let closure = self.inside(Surrounding::Closure, |this| {
            let parameters = this.closure_parameters(&params, node);
            let effects = match (closure.effects(), closure.return_type()) {
                (Some(row), _) => Some(this.base.row(&row)),
                // `-> T` without effects means that there are none.
                (None, Some(_)) => Some(Row::default()),
                (None, None) => None,
            };
            Closure {
                parameters,
                result: closure.return_type().map(|ty| this.base.ty(&ty)),
                effects,
                value: this.value_or_assignment(
                    closure.body().as_ref(),
                    closure.assignment().as_ref(),
                    node,
                ),
                form: ClosureForm::Fn,
            }
        });
        Expr::Closure(Box::new(closure))
    }

    /// Resolves the parameters of a closure, and makes their variables visible.
    pub(crate) fn closure_parameters(
        &mut self,
        params: &[ast::ClosureParam],
        node: NodeId,
    ) -> Vec<ClosureParameter> {
        let patterns = params.iter().map(ast::ClosureParam::pattern);
        let patterns = self.patterns(patterns, node);
        let mut parameters = Vec::new();
        for (pattern, param) in patterns.into_iter().zip(params) {
            parameters.push(ClosureParameter {
                pattern,
                annotation: param.annotation().map(|ty| self.base.ty(&ty)),
            });
        }
        parameters
    }

    fn binary(&mut self, binary: &ast::BinaryExpr, node: NodeId) -> Expr {
        let left = self.optional_expr(binary.left().as_ref(), node);
        let right = self.optional_expr(binary.right().as_ref(), node);
        match operator(binary, BINARY) {
            Some(operator) => Expr::Binary {
                operator,
                left,
                right,
            },
            None => Expr::Error(self.base.missing(node)),
        }
    }

    fn unary(&mut self, unary: &ast::UnaryExpr, node: NodeId) -> Expr {
        let operand = self.optional_expr(unary.operand().as_ref(), node);
        match operator(unary, UNARY) {
            Some(operator) => Expr::Unary { operator, operand },
            None => Expr::Error(self.base.missing(node)),
        }
    }
}

/// `value.f(arguments)` or `f(arguments)`
pub(crate) fn apply(callee: Callee, arguments: Vec<Argument>) -> Expr {
    let arguments = arguments.into();
    match callee {
        Callee::Value(function) => Expr::Call {
            function,
            arguments,
        },
        Callee::Method(receiver, name) => Expr::MethodCall {
            receiver,
            name,
            arguments,
        },
    }
}
