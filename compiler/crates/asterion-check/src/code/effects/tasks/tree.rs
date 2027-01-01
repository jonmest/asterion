//! What is inside what in the code of a declaration, and where each variable gets its value.

use asterion_resolve::{
    Body, Expr, ExprId, LocalId, NamedField, Pattern, PatternId, Statement, TextPart,
};
use asterion_span::UnorderedMap;

/// Where a variable gets its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// It gets the whole value of this code, as `f` in `let f = code`.
    Code(ExprId),
    /// It is a parameter of a closure or of a clause, whose argument comes from elsewhere.
    Parameter,
    /// It gets a part of a value, or an element of a loop. Such a value is never `local`, so it
    /// never shares a variable (MODE-05).
    Part,
}

/// A variable that the code declares.
#[derive(Debug, Clone, Copy)]
pub(in crate::code) struct Binding {
    pub(in crate::code) local: LocalId,
    pub(super) source: Source,
    /// The code that it belongs to: it is declared inside of it, and nowhere else.
    pub(in crate::code) owner: ExprId,
}

/// The code of a declaration, with what is inside what.
pub(in crate::code) struct Tree<'body> {
    pub(in crate::code) body: &'body Body,
    parents: UnorderedMap<ExprId, ExprId>,
    /// Every variable that the code declares, in the order in which they were found.
    pub(in crate::code) bindings: Vec<Binding>,
}

impl<'body> Tree<'body> {
    pub(in crate::code) fn new(body: &'body Body) -> Self {
        let mut tree = Tree {
            body,
            parents: UnorderedMap::default(),
            bindings: Vec::new(),
        };
        let mut open = vec![body.value];
        while let Some(id) = open.pop() {
            tree.declared_in(id);
            for part in parts(body, id) {
                tree.parents.insert(part, id);
                open.push(part);
            }
        }
        tree
    }

    /// Whether `inner` is `outer` or inside of it.
    pub(in crate::code) fn is_inside(&self, inner: ExprId, outer: ExprId) -> bool {
        let mut next = Some(inner);
        while let Some(id) = next {
            if id == outer {
                return true;
            }
            next = self.parents.get(&id).copied();
        }
        false
    }

    /// The expressions around `id`, from the nearest one out.
    pub(in crate::code) fn around(&self, id: ExprId) -> Vec<ExprId> {
        let mut around = Vec::new();
        let mut next = self.parents.get(&id).copied();
        while let Some(parent) = next {
            around.push(parent);
            next = self.parents.get(&parent).copied();
        }
        around
    }

    /// Where `local` is declared, or `None` for a parameter of the declaration.
    pub(super) fn binding(&self, local: LocalId) -> Option<&Binding> {
        self.bindings.iter().find(|binding| binding.local == local)
    }

    /// Whether `local` is declared inside of `id`.
    pub(super) fn is_declared_in(&self, local: LocalId, id: ExprId) -> bool {
        self.binding(local)
            .is_some_and(|binding| self.is_inside(binding.owner, id))
    }

    /// The variables that the code `id` uses, with the expression of each use, in the order of the
    /// code.
    pub(super) fn uses(&self, id: ExprId) -> Vec<(LocalId, ExprId)> {
        let mut uses = Vec::new();
        let mut open = vec![id];
        while let Some(id) = open.pop() {
            if let Expr::Local(local) = self.body.expressions[id].content {
                uses.push((local, id));
            }
            let mut inner = parts(self.body, id);
            inner.reverse();
            open.extend(inner);
        }
        uses
    }

    /// Notes the variables that `id` declares itself.
    fn declared_in(&mut self, id: ExprId) {
        let content = &self.body.expressions[id].content;
        if let Expr::Block { statements, .. } = content {
            for statement in statements {
                if let Statement::Let { pattern, value, .. } = statement {
                    self.bind(*pattern, Source::Code(*value), id);
                }
            }
        }
        if let Expr::IfLet { pattern, value, .. } | Expr::WhileLet { pattern, value, .. } = content
        {
            self.bind(*pattern, Source::Code(*value), id);
        }
        if let Expr::Match { value, arms } = content {
            for arm in arms {
                self.bind(arm.pattern, Source::Code(*value), arm.value);
            }
        }
        if let Expr::For { pattern, body, .. } = content {
            self.bind(*pattern, Source::Part, *body);
        }
        if let Expr::Closure(closure) = content {
            for parameter in &closure.parameters {
                self.bind(parameter.pattern, Source::Parameter, id);
            }
        }
        if let Expr::Handle {
            clauses, on_return, ..
        } = content
        {
            for clause in clauses {
                for parameter in &clause.parameters {
                    self.bind(*parameter, Source::Parameter, clause.value);
                }
            }
            if let Some(on_return) = on_return {
                self.bind(on_return.pattern, Source::Part, on_return.value);
            }
        }
    }

    /// Notes the variables of a pattern. Only a variable for the whole value gets the source.
    fn bind(&mut self, pattern: PatternId, source: Source, owner: ExprId) {
        let mut open = vec![(pattern, source)];
        while let Some((pattern, source)) = open.pop() {
            match &self.body.patterns[pattern].content {
                Pattern::Variable(local, inner) => {
                    let local = *local;
                    self.bindings.push(Binding {
                        local,
                        source,
                        owner,
                    });
                    open.extend(inner.map(|inner| (inner, Source::Part)));
                }
                Pattern::Or(alternatives) => {
                    open.extend(alternatives.iter().map(|part| (*part, source)));
                }
                Pattern::Constructor { payload, .. } => {
                    let payload = payload.iter().flatten();
                    open.extend(payload.map(|part| (*part, Source::Part)));
                }
                Pattern::Record { fields, .. } => {
                    open.extend(fields.iter().map(|field| (field.pattern, Source::Part)));
                }
                Pattern::Tuple(parts) => {
                    open.extend(parts.iter().map(|part| (*part, Source::Part)));
                }
                Pattern::List { elements, rest } => {
                    let parts = elements.iter().chain(rest);
                    open.extend(parts.map(|part| (*part, Source::Part)));
                }
                Pattern::Text(text) => open.push((text.steps, Source::Part)),
                Pattern::Error(_) | Pattern::Wildcard | Pattern::Literal(..) => {}
            }
        }
    }
}

/// The expressions directly inside of `id`, in the order of the code.
#[must_use]
pub fn parts(body: &Body, id: ExprId) -> Vec<ExprId> {
    use Expr as E;
    let content = &body.expressions[id].content;
    match content {
        E::Error(_)
        | E::Literal(_)
        | E::Local(_)
        | E::Function(_)
        | E::Const(_)
        | E::Constructor(_)
        | E::Operation { .. }
        | E::FunctionOf { .. }
        | E::Resume
        // The place itself is a part of the assignment.
        | E::Current(_)
        | E::Break
        | E::Continue
        | E::NamedField(NamedField { value: None, .. })
        | E::Return(None)
        | E::Stop(None) => Vec::new(),
        E::Display(value)
        | E::Embedded(value)
        | E::NamedField(NamedField {
            value: Some(value), ..
        })
        | E::Question(value)
        | E::Return(Some(value))
        | E::Stop(Some(value))
        | E::Unary { operand: value, .. }
        | E::Field { value, .. }
        | E::Element { value, .. } => vec![*value],
        E::Text(text) => text
            .iter()
            .filter_map(|part| match part {
                TextPart::Value(value) => Some(*value),
                TextPart::Fixed(_) => None,
            })
            .collect(),
        E::Tuple(values) => values.to_vec(),
        E::List { elements, rest } => elements.iter().chain(rest).copied().collect(),
        E::Record { fields, .. } => fields.iter().map(|field| field.value).collect(),
        E::Update { base, fields } => {
            let fields = fields.iter().map(|field| field.value);
            [*base].into_iter().chain(fields).collect()
        }
        E::Binary { left, right, .. } => vec![*left, *right],
        E::Index { value, position } => vec![*value, *position],
        E::Assign { place, value } => vec![*place, *value],
        E::Closure(closure) => vec![closure.value],
        E::Template { .. }
        | E::Call { .. }
        | E::MethodCall { .. }
        | E::Block { .. }
        | E::If { .. }
        | E::IfLet { .. }
        | E::Match { .. }
        | E::Handle { .. }
        | E::For { .. }
        | E::While { .. }
        | E::WhileLet { .. } => control_parts(content),
    }
}

/// The parts of code that calls, chooses, or repeats.
fn control_parts(content: &Expr) -> Vec<ExprId> {
    use Expr as E;
    if let E::Template {
        function,
        arguments,
    }
    | E::Call {
        function,
        arguments,
    }
    | E::MethodCall {
        receiver: function,
        arguments,
        ..
    } = content
    {
        let arguments = arguments.iter().map(|argument| argument.value);
        return [*function].into_iter().chain(arguments).collect();
    }
    if let E::Block { statements, value } = content {
        let statements = statements.iter().flat_map(|statement| match statement {
            Statement::Let {
                value, otherwise, ..
            } => [Some(*value), *otherwise],
            Statement::Defer(value) | Statement::Expression(value) => [Some(*value), None],
        });
        let statements = statements.flatten();
        return statements.chain(*value).collect();
    }
    choice_parts(content)
}

/// The parts of code that chooses or repeats.
fn choice_parts(content: &Expr) -> Vec<ExprId> {
    use Expr as E;
    if let E::If {
        condition: value,
        then,
        otherwise,
    }
    | E::IfLet {
        value,
        then,
        otherwise,
        ..
    } = content
    {
        return [*value, *then].into_iter().chain(*otherwise).collect();
    }
    if let E::Match { value, arms } = content {
        let arms = arms
            .iter()
            .flat_map(|arm| arm.guard.into_iter().chain([arm.value]));
        return [*value].into_iter().chain(arms).collect();
    }
    if let E::Handle {
        value,
        clauses,
        on_return,
    } = content
    {
        let clauses = clauses.iter().map(|clause| clause.value);
        let on_return = on_return.iter().map(|on_return| on_return.value);
        return [*value]
            .into_iter()
            .chain(clauses)
            .chain(on_return)
            .collect();
    }
    if let E::For {
        items: value, body, ..
    }
    | E::While {
        condition: value,
        body,
    }
    | E::WhileLet { value, body, .. } = content
    {
        return vec![*value, *body];
    }
    Vec::new()
}
