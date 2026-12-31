//! Why a change of an array is not made in place (EXP-07).

use std::rc::Rc;

use asterion_span::UnorderedMap;

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::in_place::exits;
use crate::in_place::library::{Copied, Growing, Library};
use crate::in_place::refusals::added::{self, Added};
use crate::in_place::refusals::found::{Holds, Reason};
use crate::in_place::tree::{self, Reach};
use crate::in_place::variables::Code;
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, Field, Function, Step, VariableId};
use crate::ty::{Ty, TypeDeclaration};

/// How a variable gets part of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Via {
    /// A copy, or a part of it: `let old = items`.
    Copy,
    /// A pattern of a `match`: `Element(tag, children) => ..`.
    Pattern,
}

/// A variable that a pattern gives a part of a value to.
struct Binding {
    variable: VariableId,
    source: ExprId,
    via: Via,
}

/// What a read goes through from a variable to an array, from the variable inward.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Field,
    Element,
}

/// The array of a change, and where it comes from.
struct Root {
    variable: VariableId,
    /// From the variable inward.
    ops: Vec<Op>,
    /// The position of the first element that is read.
    position: Option<ExprId>,
    /// Whether the array is the result of another change.
    chained: bool,
}

/// A change of an array that comes from a variable.
pub(in crate::in_place) struct Found {
    pub(in crate::in_place) call: ExprId,
    root: Root,
    via: Option<Via>,
}

impl Found {
    /// Whether the array is an element of another one, or inside of one.
    pub(super) fn comes_from_element(&self) -> bool {
        self.root.ops.contains(&Op::Element)
    }
}

/// The variables that get their values from other variables, in a body.
pub(in crate::in_place) struct Bindings {
    all: Vec<Binding>,
    /// Those of each variable that the body gives a value: a long function can do that thousands of times.
    derived: UnorderedMap<VariableId, Rc<Derived>>,
}

/// The variables that get their values from one, and how.
type Derived = UnorderedMap<VariableId, Option<Via>>;

impl Bindings {
    pub(super) fn of(code: &Code<'_>) -> Self {
        let body = code.body;
        let mut found = Vec::new();
        for id in code.tree.all() {
            let expr = &body.expressions[*id];
            if let Expr::Block { steps, .. } = expr {
                for step in steps {
                    found.extend(bound(body, *step, step_via(body, *step)));
                }
            }
            if let Expr::Match { value, arms } = expr {
                for arm in arms {
                    let step = Step {
                        pattern: arm.pattern,
                        value: *value,
                    };
                    found.extend(bound(body, step, Via::Pattern));
                }
            }
        }
        let mut bindings = Self {
            all: found,
            derived: UnorderedMap::default(),
        };
        for (variable, _) in body.variables.iter() {
            if code.changes.get(&variable).is_some() {
                let derived = bindings.derived(code, variable);
                bindings.derived.insert(variable, derived);
            }
        }
        bindings
    }

    /// The variable and the variables that get a part of it.
    fn derived(&self, code: &Code<'_>, start: VariableId) -> Rc<Derived> {
        if let Some(known) = self.derived.get(&start) {
            return Rc::clone(known);
        }
        let mut derived = Derived::default();
        derived.insert(start, None);
        let mut has_grown = true;
        while has_grown {
            has_grown = false;
            for binding in &self.all {
                let from = root_of(code, binding.source)
                    .and_then(|root| derived.get(&root.variable).copied());
                let Some(from) = from else {
                    continue;
                };
                if derived.get(&binding.variable).is_some() {
                    continue;
                }
                let is_pattern = from == Some(Via::Pattern) || binding.via == Via::Pattern;
                let via = if is_pattern { Via::Pattern } else { Via::Copy };
                derived.insert(binding.variable, Some(via));
                has_grown = true;
            }
        }
        Rc::new(derived)
    }

    /// The changes of arrays that come from a variable, in code that gives the variable a value.
    pub(super) fn changes_of(
        &self,
        code: &Code<'_>,
        variable: VariableId,
        value: ExprId,
    ) -> Vec<Found> {
        let derived = self.derived(code, variable);
        let mut found = Vec::new();
        let mut left = vec![value];
        while let Some(expr) = left.pop() {
            // The state of a `fold` in the value has changes of its own.
            if let Expr::Assign {
                variable: state, ..
            } = code.body.expressions[expr]
                && state != variable
                && code.body.variables[state].holds == Holds::State
            {
                continue;
            }
            // The warning is about arrays. A map copies only a few of its nodes.
            let changing = code.library.changing(code.body, expr);
            let changing = changing.filter(|changing| {
                !matches!(
                    changing.owned,
                    BuiltIn::Collection(
                        CollectionOperation::MapPutOwned
                            | CollectionOperation::MapWithoutOwned
                            | CollectionOperation::TextAppendOwned
                    )
                )
            });
            let array = changing.map(|changing| changing.array).or_else(|| {
                let copying = code.library.copying(code.body, expr);
                copying.map(|(_, argument)| argument)
            });
            let root = array.and_then(|array| root_of(code, array));
            if let Some(root) = root
                && let Some(via) = derived.get(&root.variable)
            {
                found.push(Found {
                    call: expr,
                    root,
                    via: *via,
                });
            }
            let links = tree::children(&code.body.expressions[expr]);
            left.extend(
                links
                    .iter()
                    .filter(|l| l.reach == Reach::Here)
                    .map(|l| l.expr),
            );
        }
        found
    }
}

/// Finds the functions of a program that change an array of a parameter, or give it to one that does. The
/// caller still has the array, so each call copies it.
pub(in crate::in_place) fn copied_parameters(
    functions: &[Function],
    types: &[TypeDeclaration],
    library: &mut Library,
) {
    let own = functions.iter();
    let own = own.filter(|function| !function.body.places.is_of_library());
    let mut left: Vec<&Function> = own.collect();
    loop {
        let mut found = Vec::new();
        let mut growing = Vec::new();
        left.retain(|function| {
            let Some((copied, element)) = copied_parameter(function, types, library) else {
                return true;
            };
            found.push(copied);
            growing.extend(element.map(|element| {
                let type_parameters = function.type_parameters.clone();
                let growing = Growing {
                    type_parameters,
                    element,
                };
                (function.id, growing)
            }));
            false
        });
        if found.is_empty() {
            return;
        }
        library.copied.extend(found);
        for (function, element) in growing {
            library.growing.insert(function, element);
        }
    }
}

/// The parameter with the array, and what its elements are if the function only adds some.
fn copied_parameter(
    function: &Function,
    types: &[TypeDeclaration],
    library: &Library,
) -> Option<(Copied, Option<Added>)> {
    let body = &function.body;
    let mut expressions = body.expressions.iter();
    let changes = |id| library.changing(body, id).is_some() || library.copying(body, id).is_some();
    if !expressions.any(|(id, _)| changes(id)) {
        return None;
    }
    let code = Code::new(body, library);
    let bindings = Bindings::of(&code);
    let mut parameters = body.parameters.iter().enumerate();
    parameters.find_map(|(position, parameter)| {
        let changes = bindings.changes_of(&code, *parameter, body.value);
        let copied = Copied {
            function: function.id,
            position,
            takes: changes.iter().any(|change| change.takes(&code)),
        };
        let added = || added::by(&code, types, changes.iter().map(|change| change.call));
        (!changes.is_empty()).then(|| (copied, added()))
    })
}

/// How the variables of a step get their values.
fn step_via(body: &Body, step: Step) -> Via {
    match body.patterns[step.pattern] {
        Pattern::Variable(_, None) => Via::Copy,
        Pattern::Any
        | Pattern::Literal(_)
        | Pattern::Variable(_, Some(_))
        | Pattern::Tuple(_)
        | Pattern::Or(_)
        | Pattern::Array { .. }
        | Pattern::Fields { .. }
        | Pattern::Wrapped(_) => Via::Pattern,
    }
}

/// The variables that a step declares, with where they get their values.
fn bound(body: &Body, step: Step, via: Via) -> Vec<Binding> {
    let declared = tree::declared(body, &[step]);
    let bindings = declared.into_iter().map(|variable| Binding {
        variable,
        source: step.value,
        via,
    });
    bindings.collect()
}

/// The variable that an array comes from, and the fields and elements in between.
fn root_of(code: &Code<'_>, mut expr: ExprId) -> Option<Root> {
    let body = code.body;
    let mut ops = Vec::new();
    let mut position = None;
    let mut chained = false;
    loop {
        let current = &body.expressions[expr];
        if let Expr::Variable(variable) = current {
            ops.reverse();
            return Some(Root {
                variable: *variable,
                ops,
                position,
                chained,
            });
        }
        if let Expr::Field { value, .. } | Expr::Element { value, .. } = current {
            ops.push(Op::Field);
            expr = *value;
            continue;
        }
        if let Expr::BuiltIn {
            function: BuiltIn::ArrayElement,
            arguments,
            ..
        } = current
        {
            let [array, index, ..] = arguments.as_ref() else {
                return None;
            };
            ops.push(Op::Element);
            position = Some(*index);
            expr = *array;
            continue;
        }
        let changing = code.library.changing(body, expr)?;
        chained = true;
        expr = changing.array;
    }
}

/// Why a change of an array is not in place. `assign` is the variable and the value that it gets.
pub(super) fn why(
    code: &Code<'_>,
    bindings: &Bindings,
    assign: (VariableId, ExprId),
    found: &Found,
) -> Reason {
    let (variable, value) = assign;
    if let Some((copied, _)) = code.library.copying(code.body, found.call) {
        return Reason::InFunction(copied.function);
    }
    if found.via == Some(Via::Pattern) {
        return Reason::InVariant;
    }
    let root = &found.root;
    let is_deep = match root.ops.as_slice() {
        [] | [Op::Field | Op::Element] => false,
        [first, rest @ ..] => *first != Op::Element || rest != [Op::Field],
    };
    let ops_are_fields = root.ops.iter().all(|op| *op == Op::Field);
    if is_deep && !ops_are_fields {
        return Reason::TooDeep;
    }
    if let Some(reason) = position(code, bindings, assign, found) {
        return reason;
    }
    if code.region(variable).is_none() {
        return Reason::Untracked;
    }
    if let Some(region) = code.region(variable)
        && region.may_change(value, None)
    {
        return Reason::CallBetween;
    }
    if root.chained {
        return Reason::Chained;
    }
    if fails_after(code, value, found.call) {
        return Reason::FailsAfter;
    }
    Reason::Other
}

/// A position that a step cannot rely on, or two positions in one step.
fn position(
    code: &Code<'_>,
    bindings: &Bindings,
    assign: (VariableId, ExprId),
    found: &Found,
) -> Option<Reason> {
    let body = code.body;
    if let Some(index) = found.root.position {
        let at = &body.expressions[index];
        if let Expr::Variable(variable) = at
            && body.variables[*variable].is_mutable
        {
            return Some(Reason::PositionChanges(*variable));
        }
        if !matches!(at, Expr::Variable(_) | Expr::Literal(_)) {
            return Some(Reason::PositionComputed);
        }
    }
    let (variable, value) = assign;
    let derived = bindings.derived(code, variable);
    let mut positions = Vec::new();
    let mut left = vec![value];
    while let Some(expr) = left.pop() {
        if let Expr::BuiltIn {
            function: BuiltIn::ArrayElement,
            arguments,
            ..
        } = &body.expressions[expr]
            && let [array, at, ..] = arguments.as_ref()
            && let Expr::Variable(read) = body.expressions[*array]
            && derived.get(&read).is_some()
        {
            positions.push(resolved(code, bindings, *at));
        }
        let links = tree::children(&body.expressions[expr]);
        left.extend(
            links
                .iter()
                .filter(|link| link.reach == Reach::Here)
                .map(|link| link.expr),
        );
    }
    if let Expr::BuiltIn { arguments, .. } | Expr::Call { arguments, .. } = &body.expressions[value]
        && let [_, at, _, ..] = arguments.as_ref()
    {
        positions.push(resolved(code, bindings, *at));
    }
    let first = positions.first().copied();
    let is_other = positions.iter().any(|at| Some(*at) != first);
    is_other.then_some(Reason::TwoPositions)
}

/// What a position is, where a variable that only keeps a value stands for that value.
fn resolved<'body>(code: &'body Code<'_>, bindings: &Bindings, at: ExprId) -> &'body Expr {
    let body = code.body;
    if let Expr::Variable(variable) = body.expressions[at] {
        let kept = bindings
            .all
            .iter()
            .find(|binding| binding.variable == variable);
        if let Some(binding) = kept.filter(|binding| binding.via == Via::Copy) {
            return &body.expressions[binding.source];
        }
    }
    &body.expressions[at]
}

/// Whether the new record has another field whose code could fail.
fn fails_after(code: &Code<'_>, value: ExprId, change: ExprId) -> bool {
    let body = code.body;
    let mut create = value;
    while let Expr::Block { value, .. } = &body.expressions[create] {
        create = *value;
    }
    let Expr::Create { fields, .. } = &body.expressions[create] else {
        return false;
    };
    let is_calculated = |field: &&Field| {
        field.value != change
            && matches!(
                body.expressions[field.value],
                Expr::Call { .. }
                    | Expr::Apply { .. }
                    | Expr::Arithmetic { .. }
                    | Expr::Perform { .. }
                    | Expr::BuiltIn { .. }
            )
            && code
                .library
                .changing(body, field.value)
                .is_none_or(|changing| !exits::cannot_fail(changing.owned))
    };
    fields.iter().any(|field| is_calculated(&field))
}

/// Whether the code of a loop or handler also shortens the array of a variable or gives it a new
/// value, as a stack does, so that it does not grow with the number of rounds.
pub(super) fn shortens(
    code: &Code<'_>,
    bindings: &Bindings,
    variable: VariableId,
    scope: ExprId,
) -> bool {
    let is_array = matches!(code.body.variables[variable].ty, Ty::Array(_));
    let assigns = code.changes.get(&variable).into_iter().flatten();
    let inside = assigns.filter(|assign| code.is_inside(**assign, scope));
    for assign in inside {
        let Expr::Assign { value, .. } = code.body.expressions[*assign] else {
            continue;
        };
        let calls = bindings.changes_of(code, variable, value);
        let takes = calls.iter().any(|found| found.takes(code));
        if takes || (is_array && calls.is_empty()) {
            return true;
        }
    }
    false
}

impl Found {
    /// Whether the change makes the array shorter.
    fn takes(&self, code: &Code<'_>) -> bool {
        let changing = code.library.changing(code.body, self.call);
        let copying = code.library.copying(code.body, self.call);
        changing.is_some_and(|changing| changing.owned == BuiltIn::ArrayTakeOwned)
            || copying.is_some_and(|(copied, _)| copied.takes)
    }
}
