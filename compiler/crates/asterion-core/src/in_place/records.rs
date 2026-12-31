//! Arrays in fields of the record in a `mut` variable (EXP-07).
//!
//! `state.items = state.items.push(x)` and `state = { ..state, items: state.items.push(x) }`
//! give the variable a new record, made from the old one, with a changed array. If the array has
//! the mark, only the old record can reach it, and nothing else has the old record after the step,
//! so the array may be changed in place and go to the new record. That holds if every other read
//! of the variable that can reach the array takes the mark away first.

use asterion_span::UnorderedSet;

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::in_place::exits::{self, Reorder};
use crate::in_place::tree;
use crate::in_place::users::Region;
use crate::in_place::variables::{Change, Code};
use crate::tree::{Expr, ExprId, Step, VariableId};

/// The names of fields, from the record in the variable inward.
pub(super) type Path = Vec<String>;

/// A read that gives away arrays that are changed in place.
pub(super) struct Sharing {
    /// The read: a variable, and the fields that are read from it.
    pub(super) read: ExprId,
    /// The variable.
    pub(super) variable: VariableId,
    /// The fields from the variable to the read.
    pub(super) fields: Path,
    /// The arrays that it gives away, from the read. An empty path is the read itself.
    pub(super) inside: Vec<Path>,
}

/// What changes for one variable.
#[derive(Default)]
pub(super) struct Planned {
    pub(super) changes: Vec<Change>,
    pub(super) sharings: Vec<Sharing>,
    pub(super) reorders: Vec<Reorder>,
    /// Variables that keep the old record or a record inside it in a step that changes an array.
    pub(super) places: Vec<VariableId>,
}

/// A variable, or a field of a record in a variable, that is read.
struct Place {
    /// The outermost field that is read, or the variable.
    top: ExprId,
    /// The variable.
    variable: VariableId,
    /// The fields from the variable to `top`.
    fields: Path,
    /// The fields from the record in the region's variable to `top`.
    path: Path,
}

/// A step that gives the variable a new record made from the old one.
#[derive(Default)]
struct Rebuilt {
    /// Variables that keep the old record or a record inside it, and where.
    copies: Vec<(VariableId, Path)>,
    /// Reads of the variable or of copies that go to the same place in the new record.
    accounted: UnorderedSet<ExprId>,
    /// Arrays that it changes.
    changes: Vec<(Path, Change)>,
    /// The fields of the new record in the order that makes nothing fail after a change.
    reorder: Option<Reorder>,
}

/// The changes of arrays in fields of the record in a variable, and the reads that give them away.
pub(super) fn plan(code: &Code<'_>, region: &Region<'_>) -> Planned {
    let assigns = code.changes.get(&region.variable).into_iter().flatten();
    let rebuilds: Vec<Rebuilt> = assigns
        .filter_map(|assign| rebuilt(code, region, *assign))
        .collect();
    let mut changed: Vec<Path> = Vec::new();
    let all = rebuilds.iter().flat_map(|rebuilt| &rebuilt.changes);
    for (path, change) in all {
        // A text has no mark that a read could take away.
        if change.owned != BuiltIn::Collection(CollectionOperation::TextAppendOwned)
            && !changed.contains(path)
        {
            changed.push(path.clone());
        }
    }
    let mut planned = Planned::default();
    if rebuilds.iter().all(|rebuilt| rebuilt.changes.is_empty()) {
        return planned;
    }
    let mut reads: Vec<(VariableId, Path)> = vec![(region.variable, Vec::new())];
    for rebuilt in &rebuilds {
        reads.extend(rebuilt.copies.iter().cloned());
    }
    let is_accounted = |read: &ExprId| rebuilds.iter().any(|done| done.accounted.contains(read));
    for (variable, base) in reads {
        for read in code.reads.get(&variable).into_iter().flatten() {
            if is_accounted(read) {
                continue;
            }
            let place = place_of(code, *read, variable, &base);
            if let Some(sharing) = sharing(code, region, place, &changed) {
                planned.sharings.push(sharing);
            }
        }
    }
    for rebuilt in rebuilds {
        planned.reorders.extend(rebuilt.reorder);
        if !rebuilt.changes.is_empty() {
            let copies = rebuilt.copies.iter().map(|(copy, _)| *copy);
            planned.places.extend(copies);
        }
        planned
            .changes
            .extend(rebuilt.changes.into_iter().map(|(_, change)| change));
    }
    planned
}

/// What a read that is no part of a step that keeps the arrays gives away.
fn sharing(
    code: &Code<'_>,
    region: &Region<'_>,
    place: Place,
    changed: &[Path],
) -> Option<Sharing> {
    let inside: Vec<Path> = changed
        .iter()
        .filter_map(|path| path.strip_prefix(place.path.as_slice()))
        .map(<[String]>::to_vec)
        .collect();
    let is_array = inside.iter().all(Vec::is_empty);
    if inside.is_empty() || (is_array && code.keeps_nothing(region, place.top)) {
        return None;
    }
    Some(Sharing {
        read: place.top,
        variable: place.variable,
        fields: place.fields,
        inside,
    })
}

/// The fields that are read from a read of a variable.
fn place_of(code: &Code<'_>, read: ExprId, variable: VariableId, base: &[String]) -> Place {
    let mut place = Place {
        top: read,
        variable,
        fields: Vec::new(),
        path: base.to_vec(),
    };
    while !code.tree.is_repeated(place.top)
        && let Some(parent) = code.tree.parent(place.top)
        && let Expr::Field { name, .. } = &code.body.expressions[parent]
    {
        place.top = parent;
        place.fields.push(name.clone());
        place.path.push(name.clone());
    }
    place
}

/// A step `x = { ..x, f: x.f.push(v) }`, `x.f = x.f.push(v)`, or one like it.
fn rebuilt(code: &Code<'_>, region: &Region<'_>, assign: ExprId) -> Option<Rebuilt> {
    let body = code.body;
    let Expr::Assign { value, .. } = &body.expressions[assign] else {
        return None;
    };
    let mut rebuilt = Rebuilt::default();
    let mut walk = Walk {
        code,
        region,
        rebuilt: &mut rebuilt,
    };
    let create = if let Expr::Block { steps, value } = &body.expressions[*value]
        && let [step] = steps.as_ref()
    {
        walk.copy(*step, &[])?;
        *value
    } else {
        // Most values are no record. A look at all steps of a long block for each of them would take long.
        if !is_record(&body.expressions[*value]) {
            return None;
        }
        // `x.f = v` keeps the old record in a step of the block around it.
        let block = code.tree.parent(assign)?;
        if let Expr::Block { steps, .. } = &body.expressions[block] {
            let mut has_copy = false;
            for step in steps {
                has_copy |= walk.copy(*step, &[]).is_some();
            }
            if has_copy && region.may_change(block, Some(assign)) {
                return None;
            }
        }
        *value
    };
    if region.may_change(*value, None) {
        return None;
    }
    if !walk.record(create, &[]) {
        return None;
    }
    walk.only_other_reads(*value, assign)?;
    let changes: Vec<Change> = rebuilt.changes.iter().map(|(_, change)| *change).collect();
    let step = exits::Step {
        body,
        value: *value,
        changes: &changes,
        safe: &[],
    };
    rebuilt.reorder = step.order(create)?.reorder();
    Some(rebuilt)
}

/// Whether an expression makes a record.
fn is_record(expr: &Expr) -> bool {
    matches!(expr, Expr::Create { variant: None, .. })
}

/// Finds the parts of a step that keep arrays where they are.
struct Walk<'step, 'code> {
    code: &'step Code<'code>,
    region: &'step Region<'code>,
    rebuilt: &'step mut Rebuilt,
}

impl Walk<'_, '_> {
    /// `let c = x`, or `let c = x.f`, where `path` is `f`.
    fn copy(&mut self, step: Step, path: &[String]) -> Option<()> {
        let body = self.code.body;
        let copy = tree::kept(body, step)?;
        let place = self.read(step.value)?;
        if place.path != path {
            return None;
        }
        self.rebuilt.accounted.insert(place.read);
        self.rebuilt.copies.push((copy, place.path));
        Some(())
    }

    /// A new record, whose fields are new code, the same fields of the old one, or changes of them.
    fn record(&mut self, create: ExprId, path: &[String]) -> bool {
        let body = self.code.body;
        let Expr::Create {
            variant: None,
            fields,
            ..
        } = &body.expressions[create]
        else {
            return false;
        };
        for field in fields {
            let mut inner = path.to_vec();
            inner.push(field.name.clone());
            self.field(field.value, &inner);
        }
        true
    }

    /// The value of a field of the new record at `path`.
    fn field(&mut self, value: ExprId, path: &[String]) {
        let body = self.code.body;
        if let Some(place) = self.read(value) {
            if place.path == path {
                self.rebuilt.accounted.insert(place.read);
            }
            return;
        }
        if let Expr::Block { steps, value } = &body.expressions[value]
            && let [step] = steps.as_ref()
            && self.copy(*step, path).is_some()
        {
            // Other code keeps the copy, which is then a read like any other.
            self.record(*value, path);
            return;
        }
        if self.record(value, path) {
            return;
        }
        let Some(changing) = self.code.library.changing(body, value) else {
            return;
        };
        let Some(place) = self.read(changing.array) else {
            return;
        };
        if place.path == path {
            self.rebuilt.accounted.insert(place.read);
            let change = Change {
                receiver: changing.array,
                call: value,
                owned: changing.owned,
                outer: None,
            };
            self.rebuilt.changes.push((path.to_vec(), change));
        }
    }

    /// Whether every read of the variable or of a copy, other than those that keep arrays where
    /// they are, is inside of the step and reads no field that the step changes.
    fn only_other_reads(&self, value: ExprId, assign: ExprId) -> Option<()> {
        let code = self.code;
        let copies = self.rebuilt.copies.iter();
        let variables = [(self.region.variable, Vec::new())]
            .into_iter()
            .chain(copies.cloned());
        for (variable, base) in variables {
            for read in code.reads.get(&variable).into_iter().flatten() {
                let is_inside = self.is_inside(*read, value);
                // A copy that a closure reads later has to have the old arrays.
                let is_copy = variable != self.region.variable;
                let is_later = is_copy && !(is_inside && code.runs_here(*read, value));
                // The steps before it can look at the arrays, as those of `map_find` do.
                if is_later && !self.is_look_before(*read, variable, &base, assign) {
                    return None;
                }
                if is_later || !is_inside || self.rebuilt.accounted.contains(read) {
                    continue;
                }
                // The arguments of a change are read before it.
                let path = place_of(code, *read, variable, &base).path;
                let mut changes = self.rebuilt.changes.iter();
                if changes.any(|(changed, change)| {
                    overlaps(changed, &path) && !self.is_inside(*read, change.call)
                }) {
                    return None;
                }
            }
        }
        Some(())
    }

    /// Whether a read of a copy is in the block of the step, before it, and keeps no array that the step
    /// changes.
    fn is_look_before(
        &self,
        read: ExprId,
        variable: VariableId,
        base: &[String],
        assign: ExprId,
    ) -> bool {
        let code = self.code;
        let Some(block) = code.tree.parent(assign) else {
            return false;
        };
        let place = place_of(code, read, variable, base);
        let mut changes = self.rebuilt.changes.iter();
        let is_other = !changes.any(|(changed, _)| overlaps(changed, &place.path));
        code.runs_before(read, block, assign)
            && (is_other || code.keeps_nothing(self.region, place.top))
    }

    /// Whether an expression is `outer` or inside of it.
    fn is_inside(&self, mut expr: ExprId, outer: ExprId) -> bool {
        while expr != outer {
            match self.code.tree.parent(expr) {
                Some(parent) => expr = parent,
                None => return false,
            }
        }
        true
    }

    /// A read of the variable or of a copy, with the fields that are read from it.
    fn read(&self, mut expr: ExprId) -> Option<Read> {
        let body = self.code.body;
        let mut fields = Vec::new();
        while let Expr::Field { value, name } = &body.expressions[expr] {
            fields.push(name.clone());
            expr = *value;
        }
        let Expr::Variable(variable) = body.expressions[expr] else {
            return None;
        };
        let mut path = if variable == self.region.variable {
            Vec::new()
        } else {
            let mut copies = self.rebuilt.copies.iter();
            copies.find(|(copy, _)| *copy == variable)?.1.clone()
        };
        path.extend(fields.into_iter().rev());
        Some(Read { read: expr, path })
    }
}

/// A read of the variable or of a copy of a record in it.
struct Read {
    /// The read of the variable.
    read: ExprId,
    /// The fields from the record in the region's variable.
    path: Path,
}

/// Whether one path is inside of the other.
fn overlaps(one: &[String], other: &[String]) -> bool {
    one.starts_with(other) || other.starts_with(one)
}
