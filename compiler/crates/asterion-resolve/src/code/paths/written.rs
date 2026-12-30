//! Names with dots, such as `order.Event.Placed` or `user.address.city`.
//!
//! The longest part at the start that names something outside of the function is looked up as a
//! whole. The names after it are fields.

use std::slice;

use asterion_diag::ErrorReported;
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::code::body::{BodyLowering, Surrounding};
use crate::code::tree::{Expr, ExprId, FunctionOwner};
use crate::derive::remote::short;
use crate::modules::item_tree::ItemKind;
use crate::modules::names::{Constructor, Definition};
use crate::modules::{module_scope, names};
use crate::types::Owner;

/// A name in a path, and the node that ends with it.
#[derive(Debug, Clone)]
pub(crate) struct Segment {
    pub(crate) token: SyntaxToken,
    pub(crate) node: NodeId,
}

/// What the first names of a path stand for together.
struct Start {
    /// How many names that are. After an unknown name, it is all of them.
    count: usize,
    content: Expr,
}

impl Start {
    fn new(count: usize, content: Expr) -> Self {
        Self { count, content }
    }

    /// For a path whose other names cannot be understood either.
    fn unknown(error: ErrorReported) -> Self {
        Self::new(usize::MAX, Expr::Error(error))
    }
}

/// What is in front of the parentheses of a call.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Callee {
    Value(ExprId),
    /// A value and the function that is looked up in the module of its type (EXP-39).
    Method(ExprId, Symbol),
}

pub(crate) fn is_upper(token: &SyntaxToken) -> bool {
    matches!(
        token.kind(),
        SyntaxKind::UpperIdent | SyntaxKind::SelfTypeKw
    )
}

/// The name after the last dot, or the index of a tuple.
fn last_name(field: &ast::FieldExpr) -> Option<SyntaxToken> {
    const NAMES: [SyntaxKind; 3] = [
        SyntaxKind::LowerIdent,
        SyntaxKind::UpperIdent,
        SyntaxKind::Integer,
    ];
    asterion_syntax::child_tokens(field.syntax()).find(|token| NAMES.contains(&token.kind()))
}

impl BodyLowering<'_> {
    /// Splits `a.b.c` into its names. Returns `None` if something else is in between.
    pub(crate) fn segments(&self, expr: &ast::Expr) -> Option<Vec<Segment>> {
        let mut segments = Vec::new();
        let mut current = expr.clone();
        while let ast::Expr::FieldExpr(field) = &current {
            let token = last_name(field)?;
            if token.kind() == SyntaxKind::Integer {
                return None;
            }
            let node = self.node(&current);
            segments.push(Segment { token, node });
            let value = field.value()?;
            current = value;
        }
        let ast::Expr::NameExpr(name) = &current else {
            return None;
        };
        let token =
            asterion_syntax::child_tokens(name.syntax()).find(|token| !token.kind().is_trivia())?;
        let node = self.node(&current);
        segments.push(Segment { token, node });
        segments.reverse();
        Some(segments)
    }

    pub(crate) fn name_or_field(&mut self, expr: &ast::Expr, node: NodeId) -> ExprId {
        if let Some(segments) = self.segments(expr) {
            return self.path(&segments);
        }
        let ast::Expr::FieldExpr(field) = expr else {
            return self.optional_expr(None, node);
        };
        let value = self.optional_expr(field.value().as_ref(), node);
        match last_name(field) {
            Some(name) => self.field(value, &name, node),
            None => self.optional_expr(None, node),
        }
    }

    fn field(&mut self, value: ExprId, name: &SyntaxToken, node: NodeId) -> ExprId {
        let content = if name.kind() == SyntaxKind::Integer {
            if let Ok(position) = name.text().parse() {
                Expr::Element { value, position }
            } else {
                let message = "no tuple has this many elements";
                Expr::Error(self.base.error(SpecRule::EXP_25, node, message))
            }
        } else if is_upper(name) {
            let message = "the names of fields start with a lowercase letter";
            Expr::Error(self.base.error(SpecRule::LEX_07, node, message))
        } else {
            Expr::Field {
                value,
                name: self.base.symbol(name),
            }
        };
        self.add(content, node)
    }

    pub(crate) fn callee(&mut self, function: &ast::Expr) -> Callee {
        if let Some(segments) = self.segments(function) {
            return self.path_callee(&segments);
        }
        // `(button.on_click)(event)` calls the function in a field (EXP-41), but `f(x).g()` is a
        // method call.
        if let ast::Expr::FieldExpr(field) = function
            && let Some(name) = last_name(field)
            && name.kind() == SyntaxKind::LowerIdent
        {
            let node = self.node(function);
            let receiver = self.optional_expr(field.value().as_ref(), node);
            return Callee::Method(receiver, self.base.symbol(&name));
        }
        Callee::Value(self.expr(function))
    }

    pub(crate) fn path_callee(&mut self, segments: &[Segment]) -> Callee {
        let (value, fields) = self.start_of_path(segments);
        match fields.split_last() {
            Some((method, fields)) if !is_upper(&method.token) => {
                let receiver = self.path_fields(value, fields);
                Callee::Method(receiver, self.base.symbol(&method.token))
            }
            _ => Callee::Value(self.path_fields(value, fields)),
        }
    }

    pub(crate) fn path(&mut self, segments: &[Segment]) -> ExprId {
        let (value, fields) = self.start_of_path(segments);
        self.path_fields(value, fields)
    }

    fn path_fields(&mut self, value: ExprId, fields: &[Segment]) -> ExprId {
        fields.iter().fold(value, |value, field| {
            self.field(value, &field.token, field.node)
        })
    }

    /// What stands before the text of a template. A variable does not hide a function of the file or an
    /// import here, so that `time < time"2027-01-31T08:30:00Z"` is right for a variable `time`.
    pub(crate) fn tag(&mut self, token: SyntaxToken) -> ExprId {
        let node = self.base.node(token.clone());
        match self.base.find(&token) {
            Some(Definition::Function(item)) => self.add(Expr::Function(item), node),
            // `regex"..."` after `import std/text/regex` is `regex.regex"..."`.
            Some(Definition::Module(_)) => {
                let tag = Segment { token, node };
                let start = self.in_module(&tag, slice::from_ref(&tag));
                self.add(start.content, node)
            }
            _ => self.path(&[Segment { token, node }]),
        }
    }

    /// Resolves the part of a path that is not a field, and returns the rest.
    fn start_of_path<'s>(&mut self, segments: &'s [Segment]) -> (ExprId, &'s [Segment]) {
        let start = match segments {
            [] => {
                let error = self.base.missing(NodeId::ROOT);
                Start::new(0, Expr::Error(error))
            }
            [first, rest @ ..] if !is_upper(&first.token) => self.lowercase(first, rest),
            [first, second, ..] if is_upper(&second.token) => {
                let words = [first.token.clone(), second.token.clone()];
                Start::new(2, constructed(self.constructor(&words)))
            }
            [first, second, ..] => Start::new(
                2,
                self.function_of(slice::from_ref(&first.token), &second.token),
            ),
            [first] => Start::new(
                1,
                constructed(self.constructor(slice::from_ref(&first.token))),
            ),
        };
        let (names, rest) = segments.split_at(start.count.min(segments.len()));
        let node = names.last().map_or(NodeId::ROOT, |segment| segment.node);
        (self.add(start.content, node), rest)
    }

    /// Resolves a path that starts with a variable, function, constant, or module.
    fn lowercase(&mut self, first: &Segment, rest: &[Segment]) -> Start {
        let token = &first.token;
        if token.kind() == SyntaxKind::ResumeKw {
            return Start::new(1, self.resume(first.node));
        }
        let name = self.base.symbol(token);
        if let Some(local) = self.local(name) {
            return Start::new(1, Expr::Local(local));
        }
        if token.kind() == SyntaxKind::SelfKw {
            let message = "only functions with a `self` parameter can use `self`";
            let error = self.base.error(SpecRule::TYP_19, first.node, message);
            return Start::new(1, Expr::Error(error));
        }
        match self.base.find(token) {
            Some(Definition::Module(_)) => self.in_module(first, rest),
            Some(Definition::Function(item)) => Start::new(1, Expr::Function(item)),
            Some(Definition::Const(item)) => Start::new(1, Expr::Const(item)),
            Some(Definition::Error(error)) => Start::unknown(error),
            // `i32.parse`
            Some(Definition::Primitive(_) | Definition::Array) if !rest.is_empty() => {
                let function = rest.first().map(|segment| segment.token.clone());
                let function = function.unwrap_or_else(|| token.clone());
                Start::new(2, self.function_of(slice::from_ref(token), &function))
            }
            None if token.text() == "resume" => Start::new(1, self.resume(first.node)),
            Some(
                Definition::Primitive(_)
                | Definition::Array
                | Definition::Type(_)
                | Definition::Trait(_)
                | Definition::Effect(_),
            )
            | None => Start::unknown(self.unknown_value(token)),
        }
    }

    fn in_module(&mut self, module: &Segment, rest: &[Segment]) -> Start {
        let words = |segments: &[&Segment]| -> Vec<_> {
            let tokens = segments.iter().map(|segment| segment.token.clone());
            tokens.collect()
        };
        match rest {
            [] => {
                let message = format!("`{}` is a module, not a value", module.token.text());
                let error = self.base.error(SpecRule::MOD_24, module.node, message);
                Start::new(1, Expr::Error(error))
            }
            [name, ..] if !is_upper(&name.token) => {
                let item = self.base.item_of(&module.token, &name.token);
                let content = match item.map(module_scope::definition) {
                    Ok(Definition::Const(item)) => Expr::Const(item),
                    Ok(Definition::Function(item)) => Expr::Function(item),
                    Ok(_) => Expr::Error(self.base.missing(name.node)),
                    Err(error) => Expr::Error(error),
                };
                Start::new(2, content)
            }
            [owner, variant, ..] if is_upper(&variant.token) => {
                let words = words(&[module, owner, variant]);
                Start::new(3, constructed(self.constructor(&words)))
            }
            [owner, function, ..] => {
                let words = words(&[module, owner]);
                Start::new(3, self.function_of(&words, &function.token))
            }
            [name] => Start::new(2, constructed(self.constructor(&words(&[module, name])))),
        }
    }

    /// Resolves `Type.name`, `Effect.name`, or `Trait.name` (EXP-39, EXP-40).
    fn function_of(&mut self, owner: &[SyntaxToken], function: &SyntaxToken) -> Expr {
        let name = self.base.symbol(function);
        let is_own = matches!(owner, [name] if name.kind() == SyntaxKind::SelfTypeKw);
        let of = if is_own && self.base.self_type.is_some() {
            FunctionOwner::Own
        } else if let Some(error) = self.function_of_variant(owner, function) {
            return Expr::Error(error);
        } else {
            match self.base.owner(owner) {
                Ok(Owner::Param(of)) => FunctionOwner::Param(of),
                Ok(Owner::Definition(Definition::Primitive(of))) => FunctionOwner::Primitive(of),
                Ok(Owner::Definition(Definition::Array)) => FunctionOwner::Array,
                Ok(Owner::Definition(Definition::Trait(of))) => {
                    match self.name_for_several_traits(of, function) {
                        Some(error) => return Expr::Error(error),
                        None => FunctionOwner::Trait(of),
                    }
                }
                Ok(Owner::Definition(Definition::Type(of))) => FunctionOwner::Declared(of),
                Ok(Owner::Definition(Definition::Effect(of))) => {
                    return self.function_of_effect(of, function);
                }
                Ok(Owner::Definition(Definition::Error(error))) | Err(error) => {
                    return Expr::Error(error);
                }
                Ok(Owner::Definition(
                    Definition::Module(_) | Definition::Function(_) | Definition::Const(_),
                )) => {
                    let node = self.base.node(function.clone());
                    return Expr::Error(self.base.missing(node));
                }
            }
        };
        Expr::FunctionOf { of, name }
    }

    /// Reports `Codec.decode(value)`, where `Codec` is a name for several traits (TYP-101).
    fn name_for_several_traits(
        &mut self,
        of: ItemId,
        function: &SyntaxToken,
    ) -> Option<ErrorReported> {
        let program = self.base.names.program;
        let parts = program.trait_names.parts(of)?;
        let has_it = |part: &ItemId| {
            let name = format!("{}.{function}", program.text(part.name));
            let tree = (program.trees)(part.file);
            tree.named(program.symbols.intern(&name)).is_some()
        };
        let part = parts.iter().filter_map(|part| part.ok()).find(has_it);
        let name = program.text(of.name);
        let message = match part {
            Some(part) => format!(
                "`{name}` is a name for several traits, and has no functions of its own: write \
                 `{}.{function}`",
                program.text(part.name)
            ),
            None => format!(
                "`{name}` is a name for several traits, and none of them has a function \
                 `{function}`"
            ),
        };
        let node = self.base.node(function.clone());
        Some(self.base.error(SpecRule::TYP_101, node, message))
    }

    /// Reports `None.map(f)`: before a function of a value stands a type here, and only a variant has the
    /// name.
    fn function_of_variant(
        &mut self,
        owner: &[SyntaxToken],
        function: &SyntaxToken,
    ) -> Option<ErrorReported> {
        let [variant] = owner else { return None };
        let name = self.base.symbol(variant);
        let is_free = self.base.names.find(name).is_none() && self.base.type_param(name).is_none();
        let ty = is_free.then(|| self.base.names.owner_of_variant(name))??;
        let node = self.base.node(variant.clone());
        let ty = self.base.text(ty.name);
        let message = format!(
            "`{variant}` is a variant of `{ty}`, and here stands a type: write \
             `{ty}.{variant}.{function}(...)`"
        );
        Some(self.base.error(SpecRule::EXP_40, node, message))
    }

    /// Resolves an operation, or a function in the module that declares the effect.
    fn function_of_effect(&mut self, effect: ItemId, function: &SyntaxToken) -> Expr {
        let name = self.base.symbol(function);
        let item = self.base.names.program.item(effect);
        let operations = match item.map(|item| &item.kind) {
            Some(ItemKind::Effect(operations)) => &operations[..],
            _ => &[],
        };
        if operations.contains(&name) {
            return Expr::Operation { effect, name };
        }
        if let Some(written) = self.written_for(effect, function) {
            return written;
        }
        if let Some(error) = self.short_form_without_api(effect, function) {
            return Expr::Error(error);
        }
        let (text, owner) = (function.text(), self.base.text(effect.name));
        if let Some(ItemKind::EffectAlias) = item.map(|item| &item.kind) {
            let node = self.base.node(function.clone());
            let message = format!(
                "`{owner}` is a name for several effects, and has no operations of its own: \
                 write the effect that has `{text}`"
            );
            return Expr::Error(self.base.error(SpecRule::EFF_37, node, message));
        }
        let missing = format!("the effect `{owner}` has no operation called `{text}`");
        let program = self.base.names.program;
        // Whether it has the effect is checked when its types are known.
        let found = program.functions_named(effect, name, self.base.item.file);
        if let Some(function) = found.first() {
            return Expr::FunctionOf {
                of: FunctionOwner::Effect {
                    effect,
                    function: function.id,
                },
                name,
            };
        }
        let home = program.modules.place_of(effect);
        let base = &mut self.base;
        let found = base.item_of_module(home, function, &missing, operations);
        match found.map(module_scope::definition) {
            Ok(Definition::Function(function)) => Expr::FunctionOf {
                of: FunctionOwner::Effect { effect, function },
                name,
            },
            Ok(_) => {
                let node = self.base.node(function.clone());
                let message = format!("`{}` is not a function", function.text());
                Expr::Error(self.base.error(SpecRule::EXP_40, node, message))
            }
            Err(error) => Expr::Error(error),
        }
    }

    /// The error for `Notes.at` and the other short forms of `deriving (Remote)` when the module of
    /// the effect has no function `fn api() -> Api`, without which they are not written (PRG-20).
    fn short_form_without_api(
        &mut self,
        effect: ItemId,
        function: &SyntaxToken,
    ) -> Option<ErrorReported> {
        let program = self.base.names.program;
        let owner = program.text(effect.name);
        let through = program.symbols.intern(&format!("{owner}.through"));
        let derived = (program.trees)(effect.file).named(through)?;
        if derived.written_for != Some(effect) || !short::is_short_form(function.text()) {
            return None;
        }
        let node = self.base.node(function.clone());
        let message = format!(
            "`deriving (Remote)` writes `{owner}.{}` only next to a function `api() -> Api`, which \
             says where the service answers; declare it in the module of `{owner}`",
            function.text()
        );
        Some(self.base.error(SpecRule::PRG_20, node, message))
    }

    /// `Notes.through`, which `deriving (Remote)` wrote for the effect (PRG-20).
    fn written_for(&mut self, effect: ItemId, function: &SyntaxToken) -> Option<Expr> {
        let program = self.base.names.program;
        let name = format!("{}.{}", program.text(effect.name), function.text());
        let tree = (program.trees)(effect.file);
        let item = tree.named(program.symbols.intern(&name))?;
        if item.written_for != Some(effect) {
            return None;
        }
        if !item.visible_to(self.base.item.file, program.modules) {
            let place = self.base.place(self.base.node(function.clone()));
            let report = names::private(item, &name, place);
            return Some(Expr::Error(self.base.diagnostics.error(report)));
        }
        Some(Expr::Function(item.id))
    }

    pub(crate) fn constructor(
        &mut self,
        words: &[SyntaxToken],
    ) -> Result<Constructor, ErrorReported> {
        self.base.constructor(words)
    }

    // [EFF-12]
    fn resume(&mut self, node: NodeId) -> Expr {
        if self.surroundings.contains(&Surrounding::Clause) {
            return Expr::Resume;
        }
        let message = "`resume` has a meaning only in the clauses of `handle`";
        Expr::Error(self.base.error(SpecRule::EFF_12, node, message))
    }
}

fn constructed(constructor: Result<Constructor, ErrorReported>) -> Expr {
    match constructor {
        Ok(constructor) => Expr::Constructor(constructor),
        Err(error) => Expr::Error(error),
    }
}
