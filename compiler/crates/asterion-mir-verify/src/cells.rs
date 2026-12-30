//! Finds the cells of a function: the objects with one field that can change (ARC-14, ARC-19).

use std::collections::BTreeMap;

use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::{Block, Class, Function, Holds, LocalId, Statement};

/// The locals that hold cells, and the class of the value in the field if a statement says it.
pub(crate) fn of(function: &Function) -> BTreeMap<LocalId, Option<Class>> {
    let locals = (0..).map(LocalId).zip(&function.locals);
    let classes = locals.clone().map(|(id, local)| (id, local.class));
    let cells = locals.filter(|(_, local)| local.holds == Holds::Cell);
    let mut scanning = Scanning {
        classes: classes.collect(),
        cells: cells.map(|(id, _)| (id, None)).collect(),
    };
    scanning.block(&function.body);
    scanning.cells
}

struct Scanning {
    classes: BTreeMap<LocalId, Class>,
    cells: BTreeMap<LocalId, Option<Class>>,
}

impl Scanning {
    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.statement(statement);
            for inner in blocks::inner_blocks(statement) {
                self.block(inner);
            }
        }
    }

    /// The first place that makes a cell, reads it, or changes it says what class its value has.
    fn statement(&mut self, statement: &Statement) {
        if let Statement::Let(cell, Value::New { fields, .. }) = statement
            && let [value] = fields.as_slice()
        {
            self.note(*cell, *value);
        }
        if let Statement::Let(value, Value::Field(cell, 0))
        | Statement::SetField {
            object: cell,
            field: 0,
            value,
        } = statement
        {
            self.note(*cell, *value);
        }
    }

    fn note(&mut self, cell: LocalId, value: LocalId) {
        if let Some(class) = self.cells.get_mut(&cell)
            && class.is_none()
        {
            *class = self.classes.get(&value).copied();
        }
    }
}
