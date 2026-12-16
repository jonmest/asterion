//! Names with dots, such as `order.Event.Placed` or `user.address.city`.
//!
//! The longest part at the start that names something outside of the function is looked up as a
//! whole. The names after it are fields.

use asterion_diag::{ErrorReported, Report};
use asterion_span::{FileId, NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::ast;
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::body::{BodyLowering, Surrounding};
use crate::code::{Expr, ExprId};
use crate::expressions::tokens;
use crate::item_tree::{Item, ItemKind, TypeShape, Visibility};
use crate::lowering::Lowering;
use crate::module_scope::definition;
use crate::names::{Constructor, Definition};
use crate::types::Owner;

/// A name in a path, and the node that ends with it.
#[derive(Debug, Clone)]
pub(crate) struct Segment {
    pub(crate) token: SyntaxToken,
    pub(crate) node: NodeId,
}

/// What is in front of the parentheses of a call.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Callee {
    Value(ExprId),
    /// A value and the function that is looked up in the module of its type (EXP-39).
    Method(ExprId, Symbol),
}

fn is_upper(token: &SyntaxToken) -> bool {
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
    tokens(field).find(|token| NAMES.contains(&token.kind()))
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
        let token = tokens(name).find(|token| !token.kind().is_trivia())?;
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

    /// Resolves the part of a path that is not a field, and returns the rest.
    fn start_of_path<'s>(&mut self, segments: &'s [Segment]) -> (ExprId, &'s [Segment]) {
        let (count, content) = match segments {
            [] => {
                let error = self.base.missing(NodeId::ROOT);
                (0, Expr::Error(error))
            }
            [first, rest @ ..] if !is_upper(&first.token) => self.lowercase(first, rest),
            [first, second, ..] if is_upper(&second.token) => {
                let words = [first.token.clone(), second.token.clone()];
                (2, constructed(self.constructor(&words)))
            }
            [first, second, ..] => (
                2,
                self.function_of(std::slice::from_ref(&first.token), &second.token),
            ),
            [first] => (
                1,
                constructed(self.constructor(std::slice::from_ref(&first.token))),
            ),
        };
        let (start, rest) = segments.split_at(count.min(segments.len()));
        let node = start.last().map_or(NodeId::ROOT, |segment| segment.node);
        (self.add(content, node), rest)
    }

    /// Resolves a path that starts with a variable, function, constant, or module.
    fn lowercase(&mut self, first: &Segment, rest: &[Segment]) -> (usize, Expr) {
        let token = &first.token;
        if token.kind() == SyntaxKind::ResumeKw {
            return (1, self.resume(first.node));
        }
        let name = self.base.symbol(token);
        if let Some(local) = self.local(name) {
            return (1, Expr::Local(local));
        }
        if token.kind() == SyntaxKind::SelfKw {
            let message = "only functions with a `self` parameter can use `self`";
            let error = self.base.error(SpecRule::TYP_19, first.node, message);
            return (1, Expr::Error(error));
        }
        match self.base.names.find(name) {
            Some(Definition::Module(_)) => self.in_module(first, rest),
            Some(Definition::Function(item)) => (1, Expr::Function(item)),
            Some(Definition::Const(item)) => (1, Expr::Const(item)),
            // Everything after an unknown module is unknown too.
            Some(Definition::Error(error)) => (usize::MAX, Expr::Error(error)),
            // `i32.parse`
            Some(Definition::Primitive(_)) if !rest.is_empty() => {
                let function = rest.first().map(|segment| segment.token.clone());
                let function = function.unwrap_or_else(|| token.clone());
                (2, self.function_of(std::slice::from_ref(token), &function))
            }
            Some(
                Definition::Primitive(_)
                | Definition::Type(_)
                | Definition::Trait(_)
                | Definition::Effect(_),
            )
            | None => (usize::MAX, Expr::Error(self.unknown_value(token))),
        }
    }

    fn in_module(&mut self, module: &Segment, rest: &[Segment]) -> (usize, Expr) {
        let words = |segments: &[&Segment]| -> Vec<_> {
            let tokens = segments.iter().map(|segment| segment.token.clone());
            tokens.collect()
        };
        match rest {
            [] => {
                let message = format!("`{}` is a module, not a value", module.token.text());
                let error = self.base.error(SpecRule::MOD_24, module.node, message);
                (1, Expr::Error(error))
            }
            [name, ..] if !is_upper(&name.token) => {
                let item = self.base.item_of(&module.token, &name.token);
                let content = match item.map(definition) {
                    Ok(Definition::Const(item)) => Expr::Const(item),
                    Ok(Definition::Function(item)) => Expr::Function(item),
                    Ok(_) => Expr::Error(self.base.missing(name.node)),
                    Err(error) => Expr::Error(error),
                };
                (2, content)
            }
            [owner, variant, ..] if is_upper(&variant.token) => {
                let words = words(&[module, owner, variant]);
                (3, constructed(self.constructor(&words)))
            }
            [owner, function, ..] => {
                let words = words(&[module, owner]);
                (3, self.function_of(&words, &function.token))
            }
            [name] => (2, constructed(self.constructor(&words(&[module, name])))),
        }
    }

    /// Resolves `Type.name`, `Effect.name`, or `Trait.name` (EXP-39, EXP-40).
    fn function_of(&mut self, owner: &[SyntaxToken], function: &SyntaxToken) -> Expr {
        let name = self.base.symbol(function);
        let definition = match self.base.owner(owner) {
            Ok(Owner::Param(of)) => return Expr::ParamFunction { of, name },
            Ok(Owner::Definition(definition)) => definition,
            Err(error) => return Expr::Error(error),
        };
        let item = match definition {
            Definition::Primitive(of) => return Expr::PrimitiveFunction { of, name },
            Definition::Trait(of) => return Expr::TraitFunction { of, name },
            Definition::Error(error) => return Expr::Error(error),
            Definition::Effect(item) | Definition::Type(item) => item,
            Definition::Module(_) | Definition::Function(_) | Definition::Const(_) => {
                let node = self.base.node(function.clone());
                return Expr::Error(self.base.missing(node));
            }
        };
        let kind = self.base.names.program.item(item).map(|item| &item.kind);
        let (text, owner) = (function.text(), self.base.text(item.name));
        let mut missing = format!("there is no function `{text}` for the type `{owner}`");
        let mut operations: &[Symbol] = &[];
        if let Some(ItemKind::Effect(known)) = kind {
            if known.contains(&name) {
                return Expr::Operation { effect: item, name };
            }
            missing = format!("the effect `{owner}` has no operation called `{text}`");
            operations = known;
        }
        let base = &mut self.base;
        let found = base.item_of_module(item.file, function, &missing, operations);
        match found.map(self::definition) {
            Ok(Definition::Function(item)) => Expr::Function(item),
            Ok(_) => {
                let node = self.base.node(function.clone());
                let message = format!("`{}` is not a function", function.text());
                Expr::Error(self.base.error(SpecRule::EXP_40, node, message))
            }
            Err(error) => Expr::Error(error),
        }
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

impl Lowering<'_> {
    /// Finds what `Open`, `OrderStatus.Open`, or `shop_api.Open` creates (MOD-28).
    pub(crate) fn constructor(
        &mut self,
        words: &[SyntaxToken],
    ) -> Result<Constructor, ErrorReported> {
        match words {
            [name] if name.kind() != SyntaxKind::SelfTypeKw => {
                let found = self.names.constructors(self.symbol(name)).to_vec();
                self.only_one(&found, name)
            }
            [module, name] if !is_upper(module) => {
                let file = self.module(module)?;
                let found = self.constructors_in(file, self.symbol(name));
                if found.is_empty() {
                    let item = self.item_of(module, name)?;
                    return Err(self.creates_nothing(&definition(item), name));
                }
                self.only_one(&found, name)
            }
            [owner @ .., name] if !owner.is_empty() => {
                let owner = self.owner(owner)?;
                self.variant_of(&owner, name)
            }
            _ => self
                .owner(words)
                .and_then(|_| Err(self.missing(NodeId::ROOT))),
        }
    }

    fn variant_of(
        &mut self,
        owner: &Owner,
        name: &SyntaxToken,
    ) -> Result<Constructor, ErrorReported> {
        let node = self.node(name.clone());
        let item = match owner {
            Owner::Definition(Definition::Error(error)) => return Err(*error),
            Owner::Definition(Definition::Type(item)) => self.names.program.item(*item),
            Owner::Definition(_) | Owner::Param(_) => None,
        };
        let symbol = self.symbol(name);
        let variants = item.map(|item| self.variants_of(item)).unwrap_or_default();
        match item {
            Some(item) if variants.contains(&symbol) => Ok(Constructor::Variant {
                of: item.id,
                name: symbol,
            }),
            _ => {
                let message = format!("this type has no variant called `{}`", name.text());
                let report = Report::new(SpecRule::MOD_28, self.place(node), message);
                let names = variants.iter().map(|name| self.text(*name));
                let report = crate::suggest::did_you_mean(report, name.text(), names);
                Err(self.diagnostics.error(report))
            }
        }
    }

    /// The constructors called `name` that another module offers.
    fn constructors_in(&self, file: FileId, name: Symbol) -> Vec<Constructor> {
        let tree = (self.names.program.trees)(file);
        let visible = tree.items.iter().filter(|item| {
            let is_own = item.id.file == self.item.file;
            is_own || item.visibility != Visibility::Private
        });
        let visible: Vec<&Item> = visible.collect();
        let itself = visible.iter().find(|item| item.id.name == name);
        if let Some(item) = itself
            && let ItemKind::Type(TypeShape::Record | TypeShape::Other, abstraction) = &item.kind
            && (*abstraction == crate::Abstraction::Transparent || file == self.item.file)
        {
            return vec![Constructor::Type(item.id)];
        }
        let with_variant = visible
            .iter()
            .filter(|item| self.variants_of(item).contains(&name));
        with_variant
            .map(|item| Constructor::Variant { of: item.id, name })
            .collect()
    }

    fn only_one(
        &mut self,
        found: &[Constructor],
        name: &SyntaxToken,
    ) -> Result<Constructor, ErrorReported> {
        match found {
            [only] => Ok(*only),
            [] => match self.names.find(self.symbol(name)) {
                Some(definition) => Err(self.creates_nothing(&definition, name)),
                None => Err(self.unknown(name, "type or variant", &[])),
            },
            _ => {
                let text = name.text();
                let owners = found.iter().filter_map(|constructor| match constructor {
                    Constructor::Variant { of, .. } => Some(*of),
                    Constructor::Type(_) => None,
                });
                let options: Vec<_> = owners
                    .map(|owner| format!("`{}.{text}`", self.text(owner.name)))
                    .collect();
                let message = format!("several types have a variant called `{text}`");
                let node = self.node(name.clone());
                let report = Report::new(SpecRule::MOD_28, self.place(node), message)
                    .note(format!("write {}", options.join(" or ")));
                Err(self.diagnostics.error(report))
            }
        }
    }

    /// Reports the name of a type, trait, or effect where a value is needed.
    fn creates_nothing(&mut self, definition: &Definition, name: &SyntaxToken) -> ErrorReported {
        let text = name.text();
        let (rule, message) = match definition {
            Definition::Error(error) => return *error,
            Definition::Type(item) if item.file != self.item.file && self.is_opaque(*item) => (
                SpecRule::MOD_14,
                format!("only the module that declares `{text}` can create or open it"),
            ),
            Definition::Type(_) | Definition::Primitive(_) => {
                (SpecRule::MOD_24, format!("`{text}` is a type, not a value"))
            }
            Definition::Trait(_) => (
                SpecRule::MOD_24,
                format!("`{text}` is a trait, not a value"),
            ),
            Definition::Effect(_) => (
                SpecRule::MOD_24,
                format!("`{text}` is an effect, not a value"),
            ),
            Definition::Module(_) | Definition::Function(_) | Definition::Const(_) => {
                return self.unknown(name, "type or variant", &[]);
            }
        };
        self.error(rule, self.node(name.clone()), message)
    }

    fn is_opaque(&self, id: asterion_span::ItemId) -> bool {
        let item = self.names.program.item(id);
        item.is_some_and(|item| matches!(item.kind, ItemKind::Type(_, crate::Abstraction::Opaque)))
    }
}
