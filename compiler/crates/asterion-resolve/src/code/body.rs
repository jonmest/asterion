//! Resolves the code of functions, constants, and tests.

use asterion_diag::{Diagnostics, Edit, ErrorReported, Fix, Report};
use asterion_span::{Arena, NodeId, Symbol, UnorderedSet};
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxToken;
use asterion_syntax::ast::{self, AstNode};

use crate::code::pattern_tree::Pattern;
use crate::code::tree::{
    Body, ClauseForm, Expr, ExprId, Local, LocalId, Located, Mutability, PatternId, Piped,
};
use crate::derive;
use crate::lowering::Lowering;
use crate::modules::names::Names;
use crate::source_map::{Author, Declaration, Parent, Read};

/// Resolves the code of a declaration, if it has any. `syntax_error` is the proof that the parser
/// reported errors in this file, if it did.
#[must_use]
pub fn body(
    declaration: &Declaration,
    names: &Names<'_>,
    syntax_error: Option<ErrorReported>,
) -> (Option<Body>, Diagnostics) {
    let base = Lowering::new(names, declaration, syntax_error, Read::Everything);
    if let Parent::Derived(derivation) = &declaration.parent {
        let body = derive::code::body(declaration, derivation, base);
        return (body, Diagnostics::default());
    }
    let mut lowering = BodyLowering {
        base,
        expressions: Arena::default(),
        patterns: Arena::default(),
        locals: Arena::default(),
        visible: Vec::new(),
        used: UnorderedSet::default(),
        written: UnorderedSet::default(),
        piped: Vec::new(),
        surroundings: Vec::new(),
    };
    let mut parameters = Vec::new();
    let value = match &declaration.syntax {
        ast::Item::Fn(function) if has_body(function, &declaration.parent) => {
            parameters = lowering.parameters(function, &declaration.parent);
            lowering.optional_block(function.body().as_ref(), NodeId::ROOT)
        }
        ast::Item::Const(item) => lowering.inside(Surrounding::Value, |lowering| {
            lowering.optional_expr(item.value().as_ref(), NodeId::ROOT)
        }),
        ast::Item::Test(test) => lowering.optional_block(test.body().as_ref(), NodeId::ROOT),
        ast::Item::Fn(_)
        | ast::Item::TypeDecl(_)
        | ast::Item::Trait(_)
        | ast::Item::Impl(_)
        | ast::Item::Effect(_)
        | ast::Item::BuiltInType(_)
        | ast::Item::Extern(_) => return (None, Diagnostics::default()),
    };
    lowering.warn_about_unused(&parameters);
    let is_whole = syntax_error.is_none() || asterion_syntax::is_whole(declaration.syntax.syntax());
    let body = Body {
        expressions: lowering.expressions,
        patterns: lowering.patterns,
        types: lowering.base.types,
        locals: lowering.locals,
        parameters,
        value,
        piped: lowering.piped,
        is_whole,
        author: Author::Person,
    };
    let diagnostics = if is_whole {
        lowering.base.diagnostics
    } else {
        Diagnostics::default()
    };
    (Some(body), diagnostics)
}

/// Whether a function needs code here, or has some.
fn has_body(function: &ast::Fn, parent: &Parent) -> bool {
    match parent {
        Parent::File | Parent::Impl(..) => true,
        Parent::ExternBlock(_) | Parent::Derived(_) => false,
        Parent::Trait(..) => function.body().is_some(),
    }
}

/// Code that `return`, `break`, `continue`, `stop`, or `resume` can refer to or must not leave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Surrounding {
    Loop,
    Closure,
    /// A block after a call (EXP-50), which `return`, `break`, and `continue` cannot leave.
    BlockAfterCall,
    /// The code after `with` (EXP-51), which they cannot leave either.
    With,
    /// A clause of a `handle`.
    Clause(ClauseForm),
    /// The `return` clause of a `handle`. The handled code has ended there, so it has no `resume`.
    ReturnClause,
    Defer,
    /// A value outside of functions, which has nothing to return from.
    Value,
}

pub(crate) struct BodyLowering<'program> {
    pub(crate) base: Lowering<'program>,
    pub(crate) expressions: Arena<Located<Expr>>,
    pub(crate) patterns: Arena<Located<Pattern>>,
    pub(crate) locals: Arena<Local>,
    /// The variables that can be used right now. Later ones hide earlier ones (EXP-06).
    pub(crate) visible: Vec<LocalId>,
    pub(crate) used: UnorderedSet<LocalId>,
    /// The variables that get values with `=`.
    pub(crate) written: UnorderedSet<LocalId>,
    /// The calls without a gap after `|>`.
    pub(crate) piped: Vec<Piped>,
    /// What the current code is inside of, from the outside to the inside.
    pub(crate) surroundings: Vec<Surrounding>,
}

impl BodyLowering<'_> {
    fn parameters(&mut self, function: &ast::Fn, parent: &Parent) -> Vec<LocalId> {
        let list = function.params();
        let own = list.as_ref().and_then(ast::ParamList::self_param);
        let is_member = matches!(parent, Parent::Trait(..) | Parent::Impl(..));
        if let Some(own) = own.filter(|_| is_member) {
            let local = self.locals.alloc(Local {
                name: self.base.names.program.symbols.intern("self"),
                mutability: Mutability::Fixed,
                node: self.node(&own),
            });
            self.visible.push(local);
        }
        let params = list.into_iter().flat_map(|list| list.params());
        for param in params {
            if let Some(name) = param.name() {
                let mutability = match param.mutable() {
                    Some(_) => Mutability::Mutable,
                    None => Mutability::Fixed,
                };
                let local = self.declare(&name, mutability);
                self.visible.push(local);
            }
        }
        self.visible.clone()
    }

    pub(crate) fn declare(&mut self, name: &SyntaxToken, mutability: Mutability) -> LocalId {
        self.locals.alloc(Local {
            name: self.base.symbol(name),
            mutability,
            node: self.base.node(name.clone()),
        })
    }

    pub(crate) fn add(&mut self, content: Expr, node: NodeId) -> ExprId {
        self.expressions.alloc(Located { content, node })
    }

    pub(crate) fn add_pattern(&mut self, content: Pattern, node: NodeId) -> PatternId {
        self.patterns.alloc(Located { content, node })
    }

    /// The variable with this name that code here would use.
    pub(crate) fn visible_local(&self, name: Symbol) -> Option<LocalId> {
        let mut visible = self.visible.iter().copied();
        visible.rfind(|local| self.locals[*local].name == name)
    }

    /// Finds a variable and remembers that it is used.
    pub(crate) fn local(&mut self, name: Symbol) -> Option<LocalId> {
        let mut visible = self.visible.iter();
        let position = visible.rposition(|local| self.locals[*local].name == name)?;
        let found = *self.visible.get(position)?;
        self.used.insert(found);
        Some(found)
    }

    /// Reports a lowercase name that does not exist.
    pub(crate) fn unknown_value(&mut self, token: &SyntaxToken) -> ErrorReported {
        let visible = self.visible.iter();
        let names: Vec<_> = visible.map(|local| self.locals[*local].name).collect();
        self.base.unknown(token, "name", &names)
    }

    /// Runs `lower` and forgets the variables that it declares.
    pub(crate) fn scoped<T>(&mut self, lower: impl FnOnce(&mut Self) -> T) -> T {
        let count = self.visible.len();
        let result = lower(self);
        self.visible.truncate(count);
        result
    }

    pub(crate) fn inside<T>(
        &mut self,
        surrounding: Surrounding,
        lower: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.surroundings.push(surrounding);
        let result = self.scoped(lower);
        self.surroundings.pop();
        result
    }

    /// Warns about variables that nothing uses (ARC-21), but not about parameters, whose names
    /// belong to the interface of the function. After an error there are no warnings, because the
    /// use may be in the code that was not understood.
    fn warn_about_unused(&mut self, parameters: &[LocalId]) {
        if self.base.has_syntax_error() || self.base.has_errors() {
            return;
        }
        for (id, local) in self.locals.iter() {
            let name = self.base.text(local.name);
            if self.used.contains(&id) || parameters.contains(&id) || name.starts_with('_') {
                continue;
            }
            let message = if self.written.contains(&id) {
                format!("`{name}` is assigned but never read")
            } else {
                format!("`{name}` is never used; if that is on purpose, call it `_{name}`")
            };
            let place = self.base.place(local.node);
            let report = Report::new(SpecRule::ARC_21, place, message);
            let edit = Edit::Rename {
                location: place,
                to: format!("_{name}"),
                from: name.clone(),
            };
            let fix = Fix::new(format!("change it to `_{name}`"), edit);
            self.base.diagnostics.warning(report.fix(fix));
        }
    }

    pub(crate) fn optional_block(&mut self, block: Option<&ast::Block>, parent: NodeId) -> ExprId {
        if let Some(block) = block {
            return self.block(block);
        }
        let error = self.base.missing(parent);
        self.add(Expr::Error(error), parent)
    }

    pub(crate) fn optional_expr(&mut self, expr: Option<&ast::Expr>, parent: NodeId) -> ExprId {
        if let Some(expr) = expr {
            return self.expr(expr);
        }
        let error = self.base.missing(parent);
        self.add(Expr::Error(error), parent)
    }

    pub(crate) fn node(&self, node: &impl AstNode) -> NodeId {
        self.base.node(node.syntax().clone())
    }
}
