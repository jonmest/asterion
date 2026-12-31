//! Pipelines, and calls with a gap, which are functions (section 3 of the expressions chapter).

use asterion_span::NodeId;
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::code::body::{BodyLowering, Surrounding};
use crate::code::expressions;
use crate::code::paths::Callee;
use crate::code::pattern_tree::Pattern;
use crate::code::tree::{
    Argument, Closure, ClosureForm, ClosureParameter, Expr, ExprId, Local, LocalId, Mutability,
    Piped, Statement,
};

/// How long a call can be that a message repeats.
const MAX_SHOWN: usize = 80;

/// The arguments of a call that are `_`.
pub(crate) fn gaps(call: &ast::CallExpr) -> impl Iterator<Item = ast::Arg> + use<> {
    let arguments = call.arguments().into_iter();
    let arguments = arguments.flat_map(|list| list.arguments());
    arguments.filter(|argument| argument.gap().is_some())
}

/// The text of `call` with `names` in the places of its gaps, unless it is long.
fn with_names(call: &ast::CallExpr, names: &[&str]) -> Option<String> {
    let gaps: Vec<_> = gaps(call).filter_map(|argument| argument.gap()).collect();
    let mut text = String::new();
    let elements = call.syntax().descendants_with_tokens();
    for token in elements.filter_map(asterion_syntax::SyntaxElement::into_token) {
        match gaps.iter().position(|gap| *gap == token) {
            Some(position) => text.push_str(names.get(position)?),
            None => text.push_str(token.text()),
        }
    }
    is_short(&text).then_some(text)
}

fn is_short(text: &str) -> bool {
    text.len() <= MAX_SHOWN && !text.contains('\n')
}

/// `count` names for the parameters of a closure that `code` does not have.
fn free_names(code: &SyntaxNode, count: usize) -> Option<Vec<&'static str>> {
    const ONE: [&str; 3] = ["value", "item", "one"];
    const SEVERAL: [&str; 6] = ["first", "second", "third", "a", "b", "c"];
    let words = code.descendants_with_tokens();
    let words = words.filter_map(asterion_syntax::SyntaxElement::into_token);
    let words: Vec<_> = words
        .filter(|token| token.kind() == SyntaxKind::LowerIdent)
        .collect();
    let names: &[&str] = if count == 1 { &ONE } else { &SEVERAL };
    let is_free = |name: &&&str| !words.iter().any(|word| word.text() == **name);
    let names: Vec<_> = names.iter().filter(is_free).copied().take(count).collect();
    (names.len() == count).then_some(names)
}

/// `fn(value) f(value, a)` for `f(_, a)`, with `end` after it.
fn as_closure(call: &ast::CallExpr, end: &str) -> Option<String> {
    let names = free_names(call.syntax(), gaps(call).count())?;
    let code = with_names(call, &names)?;
    Some(format!("fn({}) {code}{end}", names.join(", ")))
}

/// What `|>` needs instead of the call `f(y)`: `f(_, y)`, or `f` for `f()`.
fn with_gap(call: &ast::CallExpr) -> Option<String> {
    let function = call.function()?.syntax().text().to_string();
    let list = call.arguments()?;
    let arguments = list
        .arguments()
        .map(|argument| argument.syntax().text().to_string());
    let arguments: Vec<_> = arguments.collect();
    if arguments.is_empty() {
        return is_short(&function).then_some(function);
    }
    let whole = format!("{function}(_, {})", arguments.join(", "));
    let short = || format!("{function}(_, ...)");
    Some(if is_short(&whole) { whole } else { short() }).filter(|text| is_short(text))
}

impl BodyLowering<'_> {
    /// Resolves a call with a gap. `f(_, a())` is `{ let second = a(); fn(first) f(first, second) }`:
    /// everything but the call itself is worked out once, when the function is made.
    // [EXP-11]
    pub(crate) fn call_with_gap(&mut self, call: &ast::CallExpr, node: NodeId) -> ExprId {
        if let Some(error) = self.second_gap(call) {
            return error;
        }
        let callee = self.callee_of(call, node);
        let gap = gaps(call).next().map(|gap| self.node(&gap));
        let gap = gap.unwrap_or(node);
        let parameter = self.unnamed(gap);
        let given = self.add(Expr::Local(parameter), gap);
        let mut arguments = self.arguments_of(call, Some(given));
        let mut statements = Vec::new();
        let callee = match callee {
            Callee::Value(function) => Callee::Value(self.once(function, &mut statements)),
            Callee::Method(receiver, name) => {
                Callee::Method(self.once(receiver, &mut statements), name)
            }
        };
        for argument in &mut arguments {
            argument.value = self.once(argument.value, &mut statements);
        }
        let value = self.add(expressions::apply(callee, arguments), node);
        let pattern = self.add_pattern(Pattern::Variable(parameter, None), gap);
        let closure = Closure {
            parameters: vec![ClosureParameter {
                pattern,
                annotation: None,
            }],
            result: None,
            effects: None,
            value,
            form: ClosureForm::Gap,
        };
        let closure = self.add(Expr::Closure(Box::new(closure)), node);
        self.after(statements, closure, node)
    }

    /// Reports the second gap of a call, if it has one.
    fn second_gap(&mut self, call: &ast::CallExpr) -> Option<ExprId> {
        let second = gaps(call).nth(1)?;
        let node = self.node(&second);
        let shown = as_closure(call, "");
        let shown = shown.map_or(String::new(), |shown| format!(", as in `{shown}`"));
        let message = format!("a call has at most one `_`; for several, write a closure{shown}");
        let error = self.base.error(SpecRule::EXP_11, node, message);
        Some(self.add(Expr::Error(error), node))
    }

    /// Reports the `?` in `f(_, a)?`, where nothing was called that could fail.
    // [EXP-11]
    pub(crate) fn question_after_gap(&mut self, call: &ast::CallExpr, node: NodeId) -> ExprId {
        let called = call
            .function()
            .map(|function| function.syntax().text().to_string());
        let called = called.filter(|text| is_short(text));
        let called = called.map_or("it".to_owned(), |name| format!("`{name}`"));
        let shown = as_closure(call, "?");
        let shown = shown.map_or(String::new(), |shown| format!(", or write `{shown}`"));
        let message = format!(
            "`_` makes this a function, which has not called {called} yet, so nothing has failed \
             that `?` could pass on; write the `?` where the function is called{shown}"
        );
        let error = self.base.error(SpecRule::EXP_11, node, message);
        self.add(Expr::Error(error), node)
    }

    /// Resolves `value |> function`, which is the call `function(value)` (EXP-10).
    pub(crate) fn pipe(&mut self, pipe: &ast::PipeExpr, node: NodeId) -> ExprId {
        let value = self.optional_expr(pipe.value().as_ref(), node);
        let Some(function) = pipe.function() else {
            return self.optional_expr(None, node);
        };
        let callee = if let ast::Expr::CallExpr(call) = &function {
            if gaps(call).next().is_some() {
                let error = self.second_gap(call);
                return error.unwrap_or_else(|| self.pipe_to_gap(call, value, node));
            }
            let called = self.expr(&function);
            self.piped.push(Piped {
                call: called,
                meant: with_gap(call),
            });
            Callee::Value(called)
        } else {
            self.callee(&function)
        };
        self.pipe_to(callee, value, node)
    }

    /// Calls `callee` with the value before `|>`, which is worked out first.
    fn pipe_to(&mut self, callee: Callee, value: ExprId, node: NodeId) -> ExprId {
        // A closure sees the type of a variable, which is known before its own code.
        let is_closure = match callee {
            Callee::Value(function) => self.is_closure(function),
            Callee::Method(..) => false,
        };
        let mut statements = Vec::new();
        let value = if self.can_wait(called(callee)) && !is_closure {
            value
        } else {
            self.kept(value, &mut statements)
        };
        let argument = Argument {
            label: None,
            node: self.expressions[value].node,
            value,
        };
        let call = self.add(expressions::apply(callee, vec![argument]), node);
        self.after(statements, call, node)
    }

    /// Resolves `value |> f(_, a)`, which is the call `f(value, a)` and makes no function. If something
    /// in the call is worked out before its place, the value gets a variable, so that it still comes
    /// first (EXP-03).
    // [EXP-11]
    fn pipe_to_gap(&mut self, call: &ast::CallExpr, value: ExprId, node: NodeId) -> ExprId {
        let callee = self.callee_of(call, node);
        let mut arguments = self.arguments_of(call, Some(value));
        let mut before = arguments
            .iter()
            .take_while(|argument| argument.value != value);
        let mut statements = Vec::new();
        if !self.can_wait(called(callee)) || !before.all(|argument| self.can_wait(argument.value)) {
            let kept = self.kept(value, &mut statements);
            for argument in &mut arguments {
                if argument.value == value {
                    argument.value = kept;
                }
            }
        }
        let call = self.add(expressions::apply(callee, arguments), node);
        self.after(statements, call, node)
    }

    /// The function that a call names.
    pub(crate) fn callee_of(&mut self, call: &ast::CallExpr, node: NodeId) -> Callee {
        match call.function() {
            Some(function) => self.callee(&function),
            None => Callee::Value(self.optional_expr(None, node)),
        }
    }

    /// The arguments of a call, with its block as the last one. `gap` is what `_` stands for.
    pub(crate) fn arguments_of(
        &mut self,
        call: &ast::CallExpr,
        gap: Option<ExprId>,
    ) -> Vec<Argument> {
        let arguments = call.arguments();
        let arguments = arguments.into_iter().flat_map(|list| list.arguments());
        let mut arguments = self.arguments(arguments, gap);
        if let Some(block) = call.block() {
            arguments.push(self.block_after_call(&block));
        }
        arguments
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

    /// Whether it makes no difference if `value` is worked out later or several times.
    fn can_wait(&self, value: ExprId) -> bool {
        match self.expressions[value].content {
            Expr::Local(local) => self.locals[local].mutability == Mutability::Fixed,
            Expr::Error(_)
            | Expr::Literal(_)
            | Expr::Function(_)
            | Expr::Const(_)
            | Expr::Constructor(_)
            | Expr::Operation { .. }
            | Expr::FunctionOf { .. }
            | Expr::Closure(_)
            | Expr::NamedField(_) => true,
            Expr::Text(_)
            | Expr::Display(_)
            | Expr::Template { .. }
            | Expr::Embedded(_)
            | Expr::Resume
            | Expr::Tuple(_)
            | Expr::List { .. }
            | Expr::Record { .. }
            | Expr::Update { .. }
            | Expr::Block { .. }
            | Expr::If { .. }
            | Expr::IfLet { .. }
            | Expr::Match { .. }
            | Expr::Handle { .. }
            | Expr::For { .. }
            | Expr::While { .. }
            | Expr::WhileLet { .. }
            | Expr::Return(_)
            | Expr::Stop(_)
            | Expr::Break
            | Expr::Continue
            | Expr::Binary { .. }
            | Expr::Unary { .. }
            | Expr::Field { .. }
            | Expr::Element { .. }
            | Expr::Call { .. }
            | Expr::MethodCall { .. }
            | Expr::Index { .. }
            | Expr::Question(_)
            | Expr::Current(_)
            | Expr::Assign { .. } => false,
        }
    }

    fn is_closure(&self, value: ExprId) -> bool {
        matches!(self.expressions[value].content, Expr::Closure(_))
    }

    /// `value`, or a variable for it that `statements` get.
    fn once(&mut self, value: ExprId, statements: &mut Vec<Statement>) -> ExprId {
        if self.can_wait(value) {
            value
        } else {
            self.kept(value, statements)
        }
    }

    fn kept(&mut self, value: ExprId, statements: &mut Vec<Statement>) -> ExprId {
        let node = self.expressions[value].node;
        let local = self.unnamed(node);
        statements.push(Statement::Let {
            pattern: self.add_pattern(Pattern::Variable(local, None), node),
            annotation: None,
            value,
            otherwise: None,
        });
        self.add(Expr::Local(local), node)
    }

    /// A variable that the code does not write.
    pub(crate) fn unnamed(&mut self, node: NodeId) -> LocalId {
        self.locals.alloc(Local {
            name: self.base.names.program.symbols.intern("_"),
            mutability: Mutability::Fixed,
            node,
        })
    }

    /// `value` after `statements`, if there are any.
    fn after(&mut self, statements: Vec<Statement>, value: ExprId, node: NodeId) -> ExprId {
        if statements.is_empty() {
            return value;
        }
        let block = Expr::Block {
            statements: statements.into(),
            value: Some(value),
        };
        self.add(block, node)
    }
}

/// What is worked out before the arguments: the function, or the value before the dot.
fn called(callee: Callee) -> ExprId {
    match callee {
        Callee::Value(value) | Callee::Method(value, _) => value,
    }
}
