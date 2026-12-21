//! Finds the `Reusable` checks and the cell objects of a function (ARC-14, ARC-19).

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::{Block, Class, Function, LocalId, Statement};

/// A reuse check of an object with this shape and these fields.
#[derive(Debug, Clone)]
pub(crate) struct Guard {
    /// The old object.
    pub(crate) object: LocalId,
    /// The fields of the new object.
    pub(crate) fields: Vec<LocalId>,
}

/// The reuse checks and cells of a function.
pub(crate) struct Guards {
    /// The condition local of each `Let` of a `Reusable` check.
    pub(crate) conditions: BTreeMap<LocalId, Guard>,
    /// The locals that hold cells, and the class of the value in the cell's field if known.
    pub(crate) cells: BTreeMap<LocalId, Option<Class>>,
}

/// What kind of cell a value makes.
enum CellField {
    /// Not a cell.
    None,
    /// A cell whose field class will be found from its uses.
    Unknown,
    /// A cell whose one field has this class.
    Known(Class),
}

/// The locals found while scanning, and the classes of the function.
struct Scanning<'code> {
    classes: BTreeMap<LocalId, Class>,
    parameters: &'code [LocalId],
    conditions: BTreeMap<LocalId, Guard>,
    cells: BTreeMap<LocalId, Option<Class>>,
    set_targets: BTreeSet<LocalId>,
    field_reads: BTreeSet<LocalId>,
    from_field: BTreeSet<LocalId>,
    captured: BTreeSet<LocalId>,
    /// The locals whose variant is asked for: a cell has none, so they hold values of the program.
    matched: BTreeSet<LocalId>,
}

/// Finds the reuse checks and the cells of a function.
pub(crate) fn scan(function: &Function) -> Guards {
    let classes = function
        .locals
        .iter()
        .enumerate()
        .filter_map(|(position, local)| Some((LocalId(u32::try_from(position).ok()?), local.class)))
        .collect();
    let mut scanning = Scanning {
        classes,
        parameters: &function.parameters,
        conditions: BTreeMap::new(),
        cells: BTreeMap::new(),
        set_targets: BTreeSet::new(),
        field_reads: BTreeSet::new(),
        from_field: BTreeSet::new(),
        captured: BTreeSet::new(),
        matched: BTreeSet::new(),
    };
    scanning.block(&function.body);
    let Scanning {
        mut conditions,
        mut cells,
        set_targets,
        field_reads,
        from_field,
        captured,
        matched,
        classes,
        ..
    } = scanning;
    for target in &set_targets {
        conditions.remove(target);
    }
    cells.retain(|cell, _| {
        if matched.contains(cell) {
            return false;
        }
        let written = set_targets.contains(cell);
        let read = field_reads.contains(cell);
        if from_field.contains(cell) {
            return read || written;
        }
        (written && read) || (captured.contains(cell) && (read || written))
    });
    let mut usage = BTreeMap::new();
    collect_classes(&function.body, &classes, &cells, &mut usage);
    for (cell, class) in usage {
        if cells.get(&cell).is_some_and(Option::is_none) {
            cells.insert(cell, Some(class));
        }
    }
    Guards { conditions, cells }
}

impl Scanning<'_> {
    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.statement(statement);
            for inner in blocks::inner_blocks(statement) {
                self.block(inner);
            }
        }
    }

    fn statement(&mut self, statement: &Statement) {
        if let Statement::Let(local, Value::Reusable { object, fields, .. }) = statement {
            self.conditions.insert(
                *local,
                Guard {
                    object: *object,
                    fields: fields.clone(),
                },
            );
        }
        if let Statement::Let(_, Value::Tag(matched)) = statement {
            self.matched.insert(*matched);
        }
        if let Statement::Let(_, Value::Closure(_, captured)) = statement {
            self.captured.extend(captured.iter().copied());
        }
        if let Statement::Let(local, value) = statement {
            match self.cell_field(value) {
                CellField::None => {}
                CellField::Unknown => {
                    self.cells.entry(*local).or_insert(None);
                }
                CellField::Known(class) => {
                    self.cells.entry(*local).or_insert(Some(class));
                }
            }
            if let Value::Field(base, _) = value {
                self.field_reads.insert(*base);
                if self.parameters.contains(base) && self.classes.get(base) == Some(&Class::Object)
                {
                    self.from_field.insert(*local);
                }
            }
        }
        match statement {
            Statement::Set(local, _) => {
                self.set_targets.insert(*local);
            }
            Statement::SetField {
                object, field: 0, ..
            } => {
                self.set_targets.insert(*object);
            }
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::SetGlobal(..)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::TailCall(..)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::SetField { .. }
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    fn cell_field(&self, value: &Value) -> CellField {
        match value {
            Value::New { tag: 0, fields } if fields.len() == 1 => {
                match fields
                    .first()
                    .and_then(|field| self.classes.get(field).copied())
                {
                    Some(class) => CellField::Known(class),
                    None => CellField::Unknown,
                }
            }
            Value::Field(base, _) if self.parameters.contains(base) => CellField::Unknown,
            Value::Copy(_)
            | Value::Number(_)
            | Value::Static(_)
            | Value::Global(_)
            | Value::Arithmetic { .. }
            | Value::Negate { .. }
            | Value::Compare { .. }
            | Value::Not(_)
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::Call(..)
            | Value::CallClosure(..)
            | Value::Runtime(..)
            | Value::Reusable { .. }
            | Value::New { .. }
            | Value::Closure(..)
            | Value::Array(_)
            | Value::Field(..)
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::Types(_)
            | Value::Token(_) => CellField::None,
        }
    }
}

/// Finds a class used for the field of each cell, from reads and writes of field zero.
fn collect_classes(
    block: &Block,
    classes: &BTreeMap<LocalId, Class>,
    cells: &BTreeMap<LocalId, Option<Class>>,
    found: &mut BTreeMap<LocalId, Class>,
) {
    for statement in &block.0 {
        match statement {
            Statement::Let(local, Value::Field(base, 0)) if cells.contains_key(base) => {
                if let Some(class) = classes.get(local) {
                    found.entry(*base).or_insert(*class);
                }
            }
            Statement::SetField {
                object,
                field: 0,
                value,
            } if cells.contains_key(object) => {
                if let Some(class) = classes.get(value) {
                    found.entry(*object).or_insert(*class);
                }
            }
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::TailCall(..)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::SetField { .. }
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
        for inner in blocks::inner_blocks(statement) {
            collect_classes(inner, classes, cells, found);
        }
    }
}
