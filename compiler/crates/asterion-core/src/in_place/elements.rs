//! Arrays in fields of records that are elements of the array in a `mut` variable, and arrays that are such elements
//! themselves (EXP-07).
//!
//! `stack[i] = { ..stack[i], f: stack[i].f.push(x) }` and `stack[i].f = stack[i].f.push(x)` put
//! a record made from the element back at the same position. If the change of `stack` is in place,
//! the old record leaves the only array that had it, so its array `f` may be changed in place and go
//! to the new record. The runtime notes the outer array for such an inner array, and changes it in
//! place only while the note names the array in the variable and that one has the mark. Every other
//! read of an element gives the changed fields to [`BuiltIn::ArrayRelease`], which removes the note,
//! and every read that gives away the whole array takes the mark, and with it all notes.
//!
//! `grid[i] = grid[i].push(x)` and `grid[i][j] = x` put the changed array itself there. All that is said here about the
//! changed fields holds for the element then, and no field has a name.

use asterion_span::UnorderedSet;

use crate::built_in::BuiltIn;
use crate::in_place::exits::{self, Order, Reorder};
use crate::in_place::tree;
use crate::in_place::users::Region;
use crate::in_place::variables::{Change, Code};
use crate::pattern::Pattern;
use crate::tree::{Expr, ExprId, Step, VariableId};
use crate::ty::Ty;

/// What changes for one variable.
#[derive(Default)]
pub(super) struct Planned {
    pub(super) changes: Vec<Change>,
    pub(super) releases: Vec<Release>,
    /// Reads of the variable that give the array away, which would otherwise keep the mark.
    pub(super) shared: Vec<ExprId>,
    pub(super) reorders: Vec<Reorder>,
    /// Variables that keep the old element in a step that changes an array.
    pub(super) places: Vec<VariableId>,
}

/// A read that gives away arrays in fields of an element.
pub(super) struct Release {
    /// The read of an element, or of one of its fields.
    pub(super) read: ExprId,
    /// The fields of the element that it gives away, or none if the read is of the array itself.
    pub(super) fields: Vec<String>,
    /// The type of the element.
    pub(super) ty: Ty,
}

/// A step that puts a record made from an element, or the changed element, back at the same position.
struct Rebuilt {
    /// What it puts there.
    value: ExprId,
    create: ExprId,
    /// The copy of the array, as `old` in `let old = stack`, which the change of the array gets, or the variable itself.
    old: VariableId,
    /// The variable with the whole element, if it reads that before the new record, as in
    /// `{ ..stack[i], a: b }`.
    base: Option<VariableId>,
    /// Fields of that element that it reads, other than for the same field of the new record.
    other_fields: Vec<String>,
    /// Reads of the variable or of `old` that keep the arrays where they are.
    accounted: Vec<ExprId>,
    /// Reads of elements at a position that was read before, which cannot fail.
    safe: Vec<ExprId>,
    changes: Vec<Change>,
    /// The fields that it changes, or none if it changes the element.
    fields: Vec<String>,
}

/// The changes of arrays in records in the array of a variable, and the reads that give them away.
/// `outer` are the changes of the variable itself that happen in place.
pub(super) fn plan(code: &Code<'_>, region: &Region<'_>, outer: &[Change]) -> Planned {
    let Ty::Array(element) = &code.body.variables[region.variable].ty else {
        return Planned::default();
    };
    let found: Vec<Rebuilt> = outer
        .iter()
        .filter_map(|change| rebuilt(code, region.variable, change))
        .collect();
    let mut changed: Vec<String> = Vec::new();
    let fields = found.iter().flat_map(|rebuilt| &rebuilt.fields);
    for field in fields {
        if !changed.contains(field) {
            changed.push(field.clone());
        }
    }
    let mut planned = Planned::default();
    let mut accounted = Vec::new();
    for rebuilt in found {
        if let Some(order) = accepted(code, region, &rebuilt, &changed) {
            planned.reorders.extend(order.reorder());
            accounted.extend(rebuilt.accounted);
            if !rebuilt.changes.is_empty() {
                planned.places.extend(rebuilt.base);
            }
            planned.changes.extend(rebuilt.changes);
        }
    }
    if planned.changes.is_empty() {
        return Planned::default();
    }
    let reads = Reads {
        code,
        region,
        changed: &changed,
        element,
    };
    match reads.classify(outer, &set(accounted), &mut planned) {
        Some(()) => planned,
        None => Planned::default(),
    }
}

/// `stack[i] = { ..stack[i], f: stack[i].f.push(x) }`, `stack[i].f = stack[i].f.push(x)`,
/// `stack[i] = stack[i].push(x)`, or one like them, where every read of an element is at the same position.
fn rebuilt(code: &Code<'_>, variable: VariableId, change: &Change) -> Option<Rebuilt> {
    let body = code.body;
    if change.owned != BuiltIn::ArrayWithOwned {
        return None;
    }
    // A step whose new value cannot change the variable has no copy of it, as `grid[i][j] = 1`.
    let old = code.copies_in(change).unwrap_or(variable);
    let block = code.tree.parent(code.tree.parent(change.call)?)?;
    let Expr::Block { steps, .. } = &body.expressions[block] else {
        return None;
    };
    let Expr::BuiltIn { arguments, .. } = &body.expressions[change.call] else {
        return None;
    };
    let [_, position, value, ..] = arguments.as_ref() else {
        return None;
    };
    let Expr::Variable(position) = body.expressions[*position] else {
        return None;
    };
    let declares = |step: &&Step| body.patterns[step.pattern] == Pattern::Variable(position, None);
    let index = steps.iter().find(declares)?.value;
    let mut walk = Walk {
        code,
        variable,
        old,
        position,
        index,
        taken: Vec::new(),
        rebuilt: Rebuilt {
            value: *value,
            create: *value,
            old,
            base: None,
            other_fields: Vec::new(),
            accounted: Vec::new(),
            safe: Vec::new(),
            changes: Vec::new(),
            fields: Vec::new(),
        },
    };
    if !walk.array() {
        walk.record()?;
    }
    Some(walk.rebuilt)
}

/// Finds the parts of a step that keep arrays where they are.
struct Walk<'step, 'code> {
    code: &'step Code<'code>,
    /// The variable with the array, and its copy, as `old` in `let old = stack`.
    variable: VariableId,
    old: VariableId,
    /// The variable with the position, and the code that gives it its value.
    position: VariableId,
    index: ExprId,
    /// The reads of `Rebuilt::base` that go to the same field of the new record.
    taken: Vec<ExprId>,
    rebuilt: Rebuilt,
}

impl Walk<'_, '_> {
    /// The changed element, if that is an array. Gives `false` for anything else.
    fn array(&mut self) -> bool {
        let call = self.rebuilt.value;
        let changing = self.code.library.changing(self.code.body, call);
        let Some((array, held)) = changing.and_then(|found| Some((found.array, found.held?)))
        else {
            return false;
        };
        let Some(read) = self.element(array) else {
            return false;
        };
        self.changes(array, read, call, held);
        true
    }

    /// Notes that `call` changes an array of the element, which `array` reads from the variable in `read`.
    fn changes(&mut self, array: ExprId, read: ExprId, call: ExprId, held: BuiltIn) {
        self.rebuilt.accounted.push(read);
        self.rebuilt.changes.push(Change {
            receiver: array,
            call,
            owned: held,
            outer: Some(self.old),
        });
    }

    fn record(&mut self) -> Option<()> {
        let body = self.code.body;
        if let Expr::Block { steps, value } = &body.expressions[self.rebuilt.value]
            && let [step] = steps.as_ref()
            && let Some(record) = tree::kept(body, *step)
            && let Some(read) = self.element(step.value)
        {
            self.rebuilt.base = Some(record);
            self.rebuilt.accounted.push(read);
            self.rebuilt.create = *value;
        }
        let Expr::Create {
            variant: None,
            fields,
            ..
        } = &body.expressions[self.rebuilt.create]
        else {
            return None;
        };
        for field in fields {
            self.field(&field.name, field.value);
        }
        let Some(record) = self.rebuilt.base else {
            return Some(());
        };
        for read in self.code.reads.get(&record).into_iter().flatten() {
            // A closure that reads the element later has to have its old arrays.
            if !self.code.runs_here(*read, self.rebuilt.value) {
                return None;
            }
            if self.taken.contains(read) {
                continue;
            }
            let parent = self.code.tree.parent(*read)?;
            let Expr::Field { name, .. } = &body.expressions[parent] else {
                return None;
            };
            self.rebuilt.other_fields.push(name.clone());
        }
        Some(())
    }

    /// The value of the field `name` of the new record.
    fn field(&mut self, name: &str, value: ExprId) {
        let body = self.code.body;
        if let Expr::Field { value: record, .. } = &body.expressions[value]
            && self.is_field(value, name)
        {
            if let Some(base) = self.rebuilt.base
                && body.expressions[*record] == Expr::Variable(base)
            {
                self.taken.push(*record);
            } else if let Some(read) = self.element(*record) {
                self.rebuilt.accounted.push(read);
                self.rebuilt.safe.push(*record);
            }
            return;
        }
        let Some(changing) = self.code.library.changing(body, value) else {
            return;
        };
        let Expr::Field { value: record, .. } = &body.expressions[changing.array] else {
            return;
        };
        if let Some(held) = changing.held
            && self.is_field(changing.array, name)
            && let Some(read) = self.element(*record)
        {
            self.rebuilt.safe.push(*record);
            self.rebuilt.fields.push(name.to_owned());
            self.changes(changing.array, read, value, held);
        }
    }

    fn is_field(&self, expr: ExprId, field: &str) -> bool {
        matches!(&self.code.body.expressions[expr], Expr::Field { name, .. } if name == field)
    }

    /// The read of the variable or of `old` in a read of the element at the position.
    fn element(&self, expr: ExprId) -> Option<ExprId> {
        let body = self.code.body;
        let Expr::BuiltIn {
            function: BuiltIn::ArrayElement,
            arguments,
            ..
        } = &body.expressions[expr]
        else {
            return None;
        };
        let [array, index, ..] = arguments.as_ref() else {
            return None;
        };
        let is_array = [Expr::Variable(self.variable), Expr::Variable(self.old)]
            .contains(&body.expressions[*array]);
        (is_array && self.is_position(*index)).then_some(*array)
    }

    /// Whether an index is the position of the step: the variable with it, or the same constant or
    /// variable that does not change.
    fn is_position(&self, index: ExprId) -> bool {
        let body = self.code.body;
        let expr = &body.expressions[index];
        if *expr == Expr::Variable(self.position) {
            return true;
        }
        exits::is_constant(body, self.index) && *expr == body.expressions[self.index]
    }
}

/// Whether a step keeps the notes right, and the new order of the fields of its record if that
/// is needed for it.
fn accepted(
    code: &Code<'_>,
    region: &Region<'_>,
    rebuilt: &Rebuilt,
    changed: &[String],
) -> Option<Order> {
    if rebuilt
        .other_fields
        .iter()
        .any(|name| changed.contains(name))
    {
        return None;
    }
    for read in other_reads(code, region, rebuilt) {
        let parent = code.tree.parent(read)?;
        if code.library.counts(code.body, parent, read) {
            continue;
        }
        let field = code
            .tree
            .parent(parent)
            .map(|field| &code.body.expressions[field]);
        let Some(Expr::Field { name, .. }) = field else {
            return None;
        };
        let is_element = matches!(
            &code.body.expressions[parent],
            Expr::BuiltIn {
                function: BuiltIn::ArrayElement,
                ..
            }
        );
        if !is_element || rebuilt.fields.contains(name) {
            return None;
        }
    }
    let step = exits::Step {
        body: code.body,
        value: rebuilt.value,
        changes: &rebuilt.changes,
        safe: &rebuilt.safe,
    };
    let order = step.order(rebuilt.create)?;
    // Without a read of the element first, moving the read of the old array could move a panic.
    let is_kept = matches!(order, Order::Kept);
    (rebuilt.base.is_some() || is_kept).then_some(order)
}

fn set(reads: impl IntoIterator<Item = ExprId>) -> UnorderedSet<ExprId> {
    let mut set = UnorderedSet::default();
    for read in reads {
        set.insert(read);
    }
    set
}

/// The reads of the variable, or of its copy, in the new value, other than those that are accounted for and those in the
/// changes of its arrays.
fn other_reads(code: &Code<'_>, region: &Region<'_>, rebuilt: &Rebuilt) -> Vec<ExprId> {
    let variables = [region.variable, rebuilt.old].map(Expr::Variable);
    let mut reads = Vec::new();
    let mut left = vec![rebuilt.value];
    while let Some(expr) = left.pop() {
        if rebuilt.changes.iter().any(|change| change.call == expr) {
            continue;
        }
        let expression = &code.body.expressions[expr];
        if variables.contains(expression) && !rebuilt.accounted.contains(&expr) {
            reads.push(expr);
        }
        left.extend(tree::children(expression).into_iter().map(|link| link.expr));
    }
    reads
}

/// The other reads of the variable and of its copies in steps.
struct Reads<'reads, 'code> {
    code: &'reads Code<'code>,
    region: &'reads Region<'code>,
    changed: &'reads [String],
    element: &'reads Ty,
}

/// What a read gives away.
enum Given {
    Nothing,
    /// Arrays in the element that it reads.
    Fields(Release),
    /// The whole array.
    Array,
}

impl Reads<'_, '_> {
    /// Plans the code for each read that is not part of a step. `None` if a copy of the variable
    /// in a step is given away, which a step cannot allow.
    fn classify(
        &self,
        outer: &[Change],
        accounted: &UnorderedSet<ExprId>,
        planned: &mut Planned,
    ) -> Option<()> {
        let code = self.code;
        let receivers = set(outer.iter().map(|change| change.receiver));
        for read in code.reads_of(self.region.variable) {
            if receivers.contains(read) || accounted.contains(read) {
                continue;
            }
            match self.given(*read) {
                Given::Fields(release) => planned.releases.push(release),
                // Reads that keep nothing would keep the mark otherwise.
                Given::Array if code.keeps_nothing(self.region, *read) => {
                    planned.shared.push(*read);
                }
                Given::Nothing | Given::Array => {}
            }
        }
        for change in outer {
            let Some(old) = code.copies_in(change) else {
                continue;
            };
            let runs = code.library.runs(code.body, change.call);
            let first = runs.and_then(|(_, arguments)| arguments.first().copied());
            for read in code.reads_of(old) {
                if Some(*read) == first || accounted.contains(read) {
                    continue;
                }
                match self.given(*read) {
                    Given::Nothing => {}
                    Given::Fields(release) => planned.releases.push(release),
                    Given::Array => return None,
                }
            }
        }
        Some(())
    }

    fn given(&self, read: ExprId) -> Given {
        let code = self.code;
        let Some(parent) = code
            .tree
            .parent(read)
            .filter(|_| !code.tree.is_repeated(read))
        else {
            return Given::Array;
        };
        if !code.keeps_nothing(self.region, read) {
            return Given::Array;
        }
        if code.library.counts(code.body, parent, read) {
            return Given::Nothing;
        }
        let is_element = matches!(
            &code.body.expressions[parent],
            Expr::BuiltIn {
                function: BuiltIn::ArrayElement,
                ..
            }
        );
        if !is_element {
            return Given::Array;
        }
        if self.changed.is_empty() && code.keeps_nothing(self.region, parent) {
            return Given::Nothing;
        }
        let field = code
            .tree
            .parent(parent)
            .filter(|_| !code.tree.is_repeated(parent));
        if let Some(field) = field
            && let Expr::Field { name, .. } = &code.body.expressions[field]
        {
            if !self.changed.contains(name) || code.keeps_nothing(self.region, field) {
                return Given::Nothing;
            }
            return Given::Fields(Release {
                read: field,
                fields: Vec::new(),
                ty: self.element.clone(),
            });
        }
        Given::Fields(Release {
            read: parent,
            fields: self.changed.to_vec(),
            ty: self.element.clone(),
        })
    }
}
