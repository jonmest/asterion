//! Where the variables of a body are declared and used: in the code of the function itself, in code that runs later,
//! or in code whose failure is caught.

use std::mem;

use asterion_span::{UnorderedMap, UnorderedSet};

use crate::in_place::{self, Reach};
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, Step, VariableId};

/// Where some code is: the code that runs later, such as a closure, and the code whose failure is caught, which it
/// is in. Each is the innermost one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Place {
    pub(super) later: Option<ExprId>,
    pub(super) caught: Option<ExprId>,
}

/// A use of a variable.
#[derive(Debug, Clone, Copy)]
pub(super) struct Used {
    /// The read of it, or the assignment that gives it a value.
    pub(super) by: ExprId,
    pub(super) place: Place,
}

/// What a body does with the variables that are parameters, or that a step gives a whole value.
#[derive(Default)]
pub(super) struct Places {
    /// Where the step is that declares a variable.
    declared: UnorderedMap<VariableId, Place>,
    uses: UnorderedMap<VariableId, Vec<Used>>,
    /// The variables that code has as well that runs later than where they are declared.
    later: UnorderedSet<VariableId>,
}

impl Places {
    pub(super) fn of(body: &Body) -> Self {
        let mut found = Self::default();
        for parameter in &body.parameters {
            found.declared.insert(*parameter, Place::default());
        }
        let mut seen: UnorderedMap<ExprId, Place> = UnorderedMap::default();
        let mut left = vec![(body.value, Place::default())];
        while let Some((id, place)) = left.pop() {
            if seen.insert(id, place) == Some(place) {
                continue;
            }
            let expression = &body.expressions[id];
            if let Expr::Variable(variable) | Expr::Assign { variable, .. } = expression {
                let used = Used { by: id, place };
                found.uses.or_default(*variable).push(used);
            } else if let Expr::Block { steps, .. } = expression {
                found.declare(body, steps, place);
            }
            let catches = matches!(expression, Expr::Try { .. } | Expr::Handle { .. });
            left.extend(in_place::children(expression).into_iter().map(|link| {
                let mut inside = place;
                if link.reach == Reach::Later {
                    inside.later = Some(id);
                }
                if link.reach == Reach::Later || catches {
                    inside.caught = Some(id);
                }
                (link.expr, inside)
            }));
        }
        for (variable, _) in body.variables.iter() {
            let declared = found.declared(variable).unwrap_or_default();
            let mut uses = found.uses(variable).iter();
            if uses.any(|used| used.place.later != declared.later) {
                found.later.insert(variable);
            }
        }
        found
    }

    fn declare(&mut self, body: &Body, steps: &[Step], place: Place) {
        for step in steps {
            if let Pattern::Variable(variable, None) = body.patterns[step.pattern] {
                self.declared.insert(variable, place);
            }
        }
    }

    pub(super) fn declared(&self, variable: VariableId) -> Option<Place> {
        self.declared.get(&variable).copied()
    }

    pub(super) fn uses(&self, variable: VariableId) -> &[Used] {
        self.uses.get(&variable).map_or(&[], Vec::as_slice)
    }

    /// Takes note that the uses of one variable are uses of another one from now on, and gives them. Both are declared in
    /// the same place, and used only there.
    pub(super) fn move_uses(&mut self, from: VariableId, to: VariableId) -> Vec<Used> {
        let moved = mem::take(self.uses.or_default(from));
        self.uses.or_default(to).extend(&moved);
        moved
    }

    /// Where a variable is declared, if no code that runs later than that has it as well.
    pub(super) fn only(&self, variable: VariableId) -> Option<Place> {
        let declared = self.declared(variable)?;
        (!self.later.contains(&variable)).then_some(declared)
    }
}
