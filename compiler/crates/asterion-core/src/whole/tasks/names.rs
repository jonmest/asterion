//! The variables that a function value may change, for [`super::shared`].

use asterion_span::{UnorderedMap, UnorderedSet};

use crate::in_place;
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, PatternId, VariableId};
use crate::ty::Ty;

/// Where a function that somebody passes comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Name {
    /// A variable that can change, which the function shares (MODE-20).
    Variable(VariableId),
    /// A parameter of function type of the code, at this position. Its caller knows what it shares.
    Parameter(usize),
    /// A parameter of function type of a closure or a clause around the code, which may share anything
    /// that is around that one.
    Given(VariableId),
}

/// The code of a function, with where its variables come from.
pub(super) struct Names<'program> {
    pub(super) body: &'program Body,
    /// The code whose value a variable of function type has.
    values: UnorderedMap<VariableId, ExprId>,
    /// For each parameter of a closure or a clause, the code of the closure or clause.
    owners: UnorderedMap<VariableId, ExprId>,
}

impl<'program> Names<'program> {
    pub(super) fn new(body: &'program Body) -> Self {
        let mut names = Self {
            body,
            values: UnorderedMap::default(),
            owners: UnorderedMap::default(),
        };
        for (_, expression) in body.expressions.iter() {
            names.note(expression);
        }
        names
    }

    fn note(&mut self, expression: &Expr) {
        if let Expr::Block { steps, .. } = expression {
            for step in steps {
                self.bind(step.pattern, step.value);
            }
        } else if let Expr::Match { value, arms } = expression {
            for arm in arms {
                self.bind(arm.pattern, *value);
            }
        } else if let Expr::Closure {
            parameters, value, ..
        } = expression
        {
            self.own(parameters, *value);
        } else if let Expr::Handle { handlers, .. } = expression {
            let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
            for clause in clauses {
                self.own(&clause.parameters, clause.value);
            }
        }
    }

    /// Only a variable for the whole value can hold a function that shares a variable, because nothing
    /// else can be put into a value (MODE-05).
    fn bind(&mut self, pattern: PatternId, value: ExprId) {
        if let Pattern::Variable(variable, _) = &self.body.patterns[pattern]
            && self.is_function(*variable)
        {
            self.values.insert(*variable, value);
        }
    }

    fn own(&mut self, parameters: &[VariableId], code: ExprId) {
        for parameter in parameters {
            if self.is_function(*parameter) {
                self.owners.insert(*parameter, code);
            }
        }
    }

    pub(super) fn is_function(&self, variable: VariableId) -> bool {
        matches!(self.body.variables[variable].ty, Ty::Function { .. })
    }

    /// What the code of these expressions uses, each once and in the order of the code. A closure in it
    /// gets its arguments from code that is in there as well, or from somebody who can only pass what is
    /// its own. The same holds for a clause, whose operation is performed by the task that it runs for.
    pub(super) fn of(&self, codes: &[ExprId]) -> Vec<Name> {
        let mut found = Vec::new();
        let mut seen: UnorderedSet<VariableId> = UnorderedSet::default();
        let mut open: Vec<ExprId> = codes.iter().rev().copied().collect();
        let mut entered: UnorderedSet<ExprId> = UnorderedSet::default();
        while let Some(id) = open.pop() {
            entered.insert(id);
            let expression = &self.body.expressions[id];
            if let Expr::Variable(variable) | Expr::Assign { variable, .. } = expression
                && seen.insert(*variable)
            {
                let is_inside = |code: &ExprId| entered.contains(code);
                if !self.owners.get(variable).is_some_and(is_inside) {
                    found.extend(self.name(*variable));
                }
                open.extend(self.values.get(variable));
            }
            let inside = in_place::children(expression).into_iter().rev();
            open.extend(inside.map(|link| link.expr));
        }
        found
    }

    fn name(&self, variable: VariableId) -> Option<Name> {
        if self.body.variables[variable].is_mutable {
            return Some(Name::Variable(variable));
        }
        if !self.is_function(variable) {
            return None;
        }
        if self.owners.get(&variable).is_some() {
            return Some(Name::Given(variable));
        }
        let mut parameters = self.body.parameters.iter();
        let position = parameters.position(|parameter| *parameter == variable);
        position.map(Name::Parameter)
    }

    /// Whether `variable` is there when the closure or clause with the parameter `given` is called, so
    /// that a function which shares it can be passed.
    pub(super) fn is_around(&self, variable: VariableId, given: VariableId) -> bool {
        let Some(code) = self.owners.get(&given) else {
            return false;
        };
        let mut open = vec![*code];
        while let Some(id) = open.pop() {
            let expression = &self.body.expressions[id];
            if self.declares(expression, variable) {
                return false;
            }
            open.extend(
                in_place::children(expression)
                    .into_iter()
                    .map(|link| link.expr),
            );
        }
        true
    }

    fn declares(&self, expression: &Expr, variable: VariableId) -> bool {
        let mut open: Vec<PatternId> = if let Expr::Block { steps, .. } = expression {
            steps.iter().map(|step| step.pattern).collect()
        } else if let Expr::Match { arms, .. } = expression {
            arms.iter().map(|arm| arm.pattern).collect()
        } else {
            return false;
        };
        while let Some(pattern) = open.pop() {
            match &self.body.patterns[pattern] {
                Pattern::Variable(found, _) if *found == variable => return true,
                Pattern::Variable(_, inner) => open.extend(*inner),
                Pattern::Tuple(parts)
                | Pattern::Or(parts)
                | Pattern::Array {
                    elements: parts, ..
                } => open.extend(parts),
                Pattern::Fields { fields, .. } => {
                    open.extend(fields.iter().map(|field| field.pattern));
                }
                Pattern::Wrapped(inner) => open.push(*inner),
                Pattern::Any | Pattern::Literal(_) => {}
            }
        }
        false
    }
}
