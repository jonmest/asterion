//! The records whose values stay objects, because their identity or the objects that hold
//! them need one word that stands for the whole value.

use asterion_core::{Body, BuiltIn, Definition, Expr, Ty};
use asterion_span::{ItemId, UnorderedSet};
use asterion_spec::library::HELD;

use crate::context::Context;
use crate::problem::Lowered;

impl Context<'_> {
    /// The records that stay objects: a library `Held` that the runtime library makes as an object of
    /// its own, a target of a trait with direct effects, whose evidence passes it as one class to
    /// all implementations, and a value kept in a cell, which the runtime library retains and
    /// releases as an object.
    pub(crate) fn collect_boxed_records(&self) -> Lowered<UnorderedSet<ItemId>> {
        let mut found = self.native_held_records();
        self.effectful_trait_targets(&mut found)?;
        let mut containers = UnorderedSet::default();
        self.cell_containers(&mut containers, &mut found);
        self.add_cell_wrappers(&mut containers, &mut found);
        self.scan_cell_types(&containers, &mut found)?;
        Ok(found)
    }

    /// The library records named `Held`, whose values are native objects that the runtime library
    /// accounts for as one word, not records of their field.
    fn native_held_records(&self) -> UnorderedSet<ItemId> {
        let mut found = UnorderedSet::default();
        for declaration in &self.core.declared.types {
            if self.standard.contains(&declaration.id.file) && declaration.name == HELD {
                found.insert(declaration.id);
            }
        }
        found
    }

    /// The types whose values stay objects because a trait uses them as its self type. An
    /// effectful trait passes its self through the evidence closure, which has one class for all
    /// implementations; a two-word flat record also needs more than that closure's one word.
    fn effectful_trait_targets(&self, found: &mut UnorderedSet<ItemId>) -> Lowered<()> {
        for implementation in &self.core.implementations {
            let effectful = self
                .core
                .traits
                .iter()
                .find(|traited| traited.id == implementation.of)
                .is_some_and(|traited| {
                    traited.functions.iter().any(
                        |function| !matches!(&function.effects, Ty::Row(parts) if parts.is_empty()),
                    )
                });
            if effectful || self.is_two_field_record(&implementation.target)? {
                self.mark_boxed_chain(&implementation.target, found)?;
            }
        }
        Ok(())
    }

    /// Whether a type, through opaque wrappers, is a record of two fields that could be flat in
    /// two words.
    fn is_two_field_record(&self, ty: &Ty) -> Lowered<bool> {
        let Ty::Named { id, arguments, .. } = ty else {
            return Ok(false);
        };
        let declaration = self.declaration(*id)?;
        match &declaration.definition {
            Definition::Record(fields) => {
                Ok(declaration.type_parameters.is_empty() && fields.len() == 2)
            }
            Definition::Wrapper(inner) => {
                let inner = self.declared(inner, &declaration.type_parameters, arguments)?;
                self.is_two_field_record(&inner)
            }
            Definition::Sum(_) => Ok(false),
        }
    }

    /// Marks a named type, and the records its opaque wrappers stand for, as objects.
    fn mark_boxed_chain(&self, ty: &Ty, found: &mut UnorderedSet<ItemId>) -> Lowered<()> {
        let Ty::Named { id, arguments, .. } = ty else {
            return Ok(());
        };
        if !found.insert(*id) {
            return Ok(());
        }
        let declaration = self.declaration(*id)?;
        if let Definition::Wrapper(inner) = &declaration.definition {
            let inner = self.declared(inner, &declaration.type_parameters, arguments)?;
            self.mark_boxed_chain(&inner, found)?;
        }
        Ok(())
    }

    /// The types that the cell operations of the runtime library treat as a cell.
    fn cell_containers(
        &self,
        containers: &mut UnorderedSet<ItemId>,
        found: &mut UnorderedSet<ItemId>,
    ) {
        for function in &self.core.functions {
            for (_, expression) in function.body.expressions.iter() {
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
                let Expr::Variable(variable) = &function.body.expressions[*first] else {
                    continue;
                };
                if let Ty::Named { id, .. } = &function.body.variables[*variable].ty {
                    containers.insert(*id);
                    found.insert(*id);
                }
            }
        }
    }

    /// Adds the opaque types that wrap a cell container, such as `Cell[T] = Inside[T]`.
    fn add_cell_wrappers(
        &self,
        containers: &mut UnorderedSet<ItemId>,
        found: &mut UnorderedSet<ItemId>,
    ) {
        loop {
            let before = containers.len();
            for declaration in &self.core.declared.types {
                if let Definition::Wrapper(Ty::Named { id, .. }) = &declaration.definition
                    && containers.contains(id)
                {
                    containers.insert(declaration.id);
                    found.insert(declaration.id);
                }
            }
            if containers.len() == before {
                break;
            }
        }
    }

    /// Finds every value that a cell can hold, in function types, declarations, and locals, and
    /// keeps the records among them objects.
    fn scan_cell_types(
        &self,
        containers: &UnorderedSet<ItemId>,
        found: &mut UnorderedSet<ItemId>,
    ) -> Lowered<()> {
        for signature in &self.core.declared.functions {
            for parameter in &signature.parameters {
                self.scan_cell_type(parameter, containers, found)?;
            }
            self.scan_cell_type(&signature.result, containers, found)?;
        }
        for declaration in &self.core.declared.types {
            self.scan_definition(&declaration.definition, containers, found)?;
        }
        for effect in &self.core.declared.effects {
            for operation in &effect.operations {
                for parameter in &operation.parameters {
                    self.scan_cell_type(parameter, containers, found)?;
                }
                self.scan_cell_type(&operation.result, containers, found)?;
                if let Some(failure) = &operation.failure {
                    self.scan_cell_type(failure, containers, found)?;
                }
            }
        }
        for function in &self.core.functions {
            self.scan_body(&function.body, containers, found)?;
        }
        for test in &self.core.tests {
            self.scan_body(&test.body, containers, found)?;
        }
        Ok(())
    }

    fn scan_definition(
        &self,
        definition: &Definition,
        containers: &UnorderedSet<ItemId>,
        found: &mut UnorderedSet<ItemId>,
    ) -> Lowered<()> {
        match definition {
            Definition::Record(fields) => {
                for field in fields {
                    self.scan_cell_type(&field.ty, containers, found)?;
                }
            }
            Definition::Sum(variants) => {
                for variant in variants {
                    for field in &variant.fields {
                        self.scan_cell_type(&field.ty, containers, found)?;
                    }
                }
            }
            Definition::Wrapper(inner) => {
                self.scan_cell_type(inner, containers, found)?;
            }
        }
        Ok(())
    }

    fn scan_body(
        &self,
        body: &Body,
        containers: &UnorderedSet<ItemId>,
        found: &mut UnorderedSet<ItemId>,
    ) -> Lowered<()> {
        for (_, variable) in body.variables.iter() {
            self.scan_cell_type(&variable.ty, containers, found)?;
        }
        Ok(())
    }

    fn scan_cell_type(
        &self,
        ty: &Ty,
        containers: &UnorderedSet<ItemId>,
        found: &mut UnorderedSet<ItemId>,
    ) -> Lowered<()> {
        match ty {
            Ty::Named { id, arguments, .. } => {
                if containers.contains(id)
                    && let Some(value) = arguments.first()
                {
                    self.mark_boxed_chain(value, found)?;
                }
                for argument in arguments {
                    self.scan_cell_type(argument, containers, found)?;
                }
            }
            Ty::Array(element) => self.scan_cell_type(element, containers, found)?,
            Ty::Tuple(parts) | Ty::Row(parts) => {
                for part in parts {
                    self.scan_cell_type(part, containers, found)?;
                }
            }
            Ty::Function {
                parameters,
                result,
                effects,
            } => {
                for parameter in parameters {
                    self.scan_cell_type(parameter, containers, found)?;
                }
                self.scan_cell_type(result, containers, found)?;
                self.scan_cell_type(effects, containers, found)?;
            }
            Ty::Effect { arguments, .. } => {
                for argument in arguments {
                    self.scan_cell_type(argument, containers, found)?;
                }
            }
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Parameter(_)
            | Ty::Associated(_) => {}
        }
        Ok(())
    }
}
