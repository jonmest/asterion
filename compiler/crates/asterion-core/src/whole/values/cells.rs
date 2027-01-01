//! The types whose values can hold a cell whose contents can change.

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::built_in::BuiltIn;
use crate::tree::{Body, Expr, Program};
use crate::ty::{Definition, Ty, TypeDeclaration};

/// What can hold a cell: the types that always do, and the type parameters through which another
/// one can.
pub(super) struct Cells<'program> {
    /// All declared types, by their item.
    declarations: UnorderedMap<ItemId, &'program TypeDeclaration>,
    /// The types whose values always can hold a cell, whatever their type arguments are.
    always: UnorderedSet<ItemId>,
    /// For each type, the positions of its type parameters that can be a cell in a field.
    uses: UnorderedMap<ItemId, Vec<usize>>,
}

impl<'program> Cells<'program> {
    /// Finds the types that can hold a cell in the program.
    pub(super) fn of(program: &'program Program) -> Self {
        let mut declarations = UnorderedMap::default();
        for declaration in &program.declared.types {
            declarations.insert(declaration.id, declaration);
        }
        let mut always = UnorderedSet::default();
        for function in &program.functions {
            cell_variables(&function.body, &mut always);
        }
        for test in &program.tests {
            cell_variables(&test.body, &mut always);
        }
        let always = always_of(program, always, &declarations);
        let uses = uses_of(program, &always, &declarations);
        Self {
            declarations,
            always,
            uses,
        }
    }

    /// Whether a value of this type can hold a cell whose contents can change. Types that are not
    /// declared in the program count as holding one.
    pub(super) fn holds(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Row(_)
            | Ty::Effect { .. } => false,
            Ty::Named { id, arguments, .. } => {
                if self.always.contains(id) {
                    return true;
                }
                if self.declarations.get(id).is_none() {
                    return true;
                }
                let used = self.uses.get(id);
                used.is_some_and(|positions| {
                    positions
                        .iter()
                        .any(|position| match arguments.get(*position) {
                            Some(argument) => self.holds(argument),
                            None => true,
                        })
                })
            }
            Ty::Array(element) => self.holds(element),
            Ty::Tuple(parts) => parts.iter().any(|part| self.holds(part)),
            Ty::Parameter(_) | Ty::Associated(_) | Ty::Function { .. } => true,
        }
    }
}

/// The types whose values always can hold a cell, including through other such types.
fn always_of<'program>(
    program: &'program Program,
    mut always: UnorderedSet<ItemId>,
    declarations: &UnorderedMap<ItemId, &'program TypeDeclaration>,
) -> UnorderedSet<ItemId> {
    loop {
        let mut changed = false;
        for declaration in &program.declared.types {
            if always.contains(&declaration.id) {
                continue;
            }
            let fields = types_of(&declaration.definition);
            let holds = fields.iter().any(|ty| always_in(ty, &always, declarations));
            if holds {
                always.insert(declaration.id);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    always
}

/// The positions of the type parameters of each type through which a cell can be in a field.
fn uses_of<'program>(
    program: &'program Program,
    always: &UnorderedSet<ItemId>,
    declarations: &UnorderedMap<ItemId, &'program TypeDeclaration>,
) -> UnorderedMap<ItemId, Vec<usize>> {
    let mut uses: UnorderedMap<ItemId, Vec<usize>> = UnorderedMap::default();
    loop {
        let mut changed = false;
        for declaration in &program.declared.types {
            if always.contains(&declaration.id) || declaration.type_parameters.is_empty() {
                continue;
            }
            let mut bits = vec![false; declaration.type_parameters.len()];
            let env = UseTypes {
                always,
                uses: &uses,
                declarations,
            };
            for ty in types_of(&declaration.definition) {
                params_in(ty, &declaration.type_parameters, &env, &mut bits);
            }
            let positions: Vec<usize> = bits
                .iter()
                .enumerate()
                .filter_map(|(position, set)| set.then_some(position))
                .collect();
            if positions.is_empty() {
                continue;
            }
            let old = uses.get(&declaration.id).map(Vec::as_slice);
            if old != Some(positions.as_slice()) {
                uses.insert(declaration.id, positions);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    uses
}

/// Adds the types of the values that the cell operations of the program change.
fn cell_variables(body: &Body, holders: &mut UnorderedSet<ItemId>) {
    for (_, expression) in body.expressions.iter() {
        let Expr::BuiltIn {
            function: BuiltIn::Cell(_),
            arguments,
            ..
        } = expression
        else {
            continue;
        };
        let Some(first) = arguments.first() else {
            continue;
        };
        let Expr::Variable(variable) = &body.expressions[*first] else {
            continue;
        };
        if let Ty::Named { id, .. } = &body.variables[*variable].ty {
            holders.insert(*id);
        }
    }
}

/// The types of all fields of a declared type.
fn types_of(definition: &Definition) -> Vec<&Ty> {
    match definition {
        Definition::Record(fields) => fields.iter().map(|field| &field.ty).collect(),
        Definition::Sum(variants) => variants
            .iter()
            .flat_map(|variant| variant.fields.iter().map(|field| &field.ty))
            .collect(),
        Definition::Wrapper(inner) => vec![inner],
    }
}

/// Whether a value of this type always holds a cell.
fn always_in(
    ty: &Ty,
    always: &UnorderedSet<ItemId>,
    declarations: &UnorderedMap<ItemId, &TypeDeclaration>,
) -> bool {
    match ty {
        Ty::Named { id, .. } => always.contains(id) || declarations.get(id).is_none(),
        Ty::Array(element) => always_in(element, always, declarations),
        Ty::Tuple(parts) => parts
            .iter()
            .any(|part| always_in(part, always, declarations)),
        Ty::Associated(_) | Ty::Function { .. } => true,
        Ty::Integer(_)
        | Ty::Float(_)
        | Ty::Char
        | Ty::Bool
        | Ty::String
        | Ty::Unit
        | Ty::Never
        | Ty::Parameter(_)
        | Ty::Row(_)
        | Ty::Effect { .. } => false,
    }
}

/// What `params_in` reads of the types of the program.
struct UseTypes<'types, 'program> {
    /// The types whose values always hold a cell.
    always: &'types UnorderedSet<ItemId>,
    /// The type parameters of each type through which a cell can be in a field.
    uses: &'types UnorderedMap<ItemId, Vec<usize>>,
    /// All declared types, by their item.
    declarations: &'types UnorderedMap<ItemId, &'program TypeDeclaration>,
}

/// Adds the type parameters of the declaration that this type can let a cell be in.
fn params_in(ty: &Ty, parameters: &[String], env: &UseTypes<'_, '_>, bits: &mut [bool]) {
    match ty {
        Ty::Parameter(name) => match parameters.iter().position(|parameter| parameter == name) {
            Some(position) => {
                if let Some(set) = bits.get_mut(position) {
                    *set = true;
                }
            }
            None => bits.fill(true),
        },
        Ty::Named { id, arguments, .. } => {
            if env.always.contains(id) {
                return;
            }
            if env.declarations.get(id).is_none() {
                bits.fill(true);
                return;
            }
            let Some(positions) = env.uses.get(id) else {
                return;
            };
            for position in positions {
                match arguments.get(*position) {
                    Some(argument) => params_in(argument, parameters, env, bits),
                    None => bits.fill(true),
                }
            }
        }
        Ty::Array(element) => params_in(element, parameters, env, bits),
        Ty::Tuple(parts) => {
            for part in parts {
                params_in(part, parameters, env, bits);
            }
        }
        Ty::Associated(_) | Ty::Function { .. } => bits.fill(true),
        Ty::Integer(_)
        | Ty::Float(_)
        | Ty::Char
        | Ty::Bool
        | Ty::String
        | Ty::Unit
        | Ty::Never
        | Ty::Row(_)
        | Ty::Effect { .. } => {}
    }
}
