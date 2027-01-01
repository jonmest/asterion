//! The shapes of type parameters that a copy of a generic function is made for.
//!
//! A call that knows the layout of each type parameter uses a copy of the function in which those
//! layouts are fixed. Within the copy the classes of the locals and the words about types are
//! constants, so the code asks no questions about the classes at run time.

use asterion_core::{Expr, Function, Ty};
use asterion_span::ItemId;

use crate::context::Context;
use crate::problem::Lowered;
use crate::type_words::layout::Layout;
use asterion_mir::FunctionId;

/// A Core function and the layouts of its type parameters.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Specialization {
    /// The Core function.
    pub(crate) item: ItemId,
    /// The layouts of its type parameters.
    pub(crate) shape: Box<[Layout]>,
}

/// The layouts with these shapes, or `None` if one is known only at run time.
pub(crate) fn key_of(layouts: &[Layout]) -> Option<Box<[Layout]>> {
    let any = layouts.iter().any(Layout::is_dynamic);
    (!any).then(|| layouts.to_vec().into_boxed_slice())
}

/// A copy of a generic function that waits to be lowered.
#[derive(Debug, Clone)]
pub(crate) struct Waiting {
    /// The MIR function that the copy gets.
    pub(crate) id: FunctionId,
    /// The Core function to copy.
    pub(crate) item: ItemId,
    /// The layouts of its type parameters.
    pub(crate) shape: Box<[Layout]>,
}

impl Context<'_> {
    /// Whether a direct call of a function with known layouts of its type parameters can use a copy
    /// for their shape.
    pub(crate) fn can_specialize(&mut self, id: ItemId) -> bool {
        if let Some(found) = self.specializable.get(&id) {
            return *found;
        }
        let can = self.naming.is_none()
            && self.code.get(&id).is_some_and(|function| {
                !function.type_parameters.is_empty() && tail_calls_keep_types(function)
            });
        self.specializable.insert(id, can);
        can
    }

    /// The MIR function of a Core function for the shape of the type parameters of a call, which is
    /// lowered later if it is new.
    pub(crate) fn specialized(&mut self, id: ItemId, shape: Box<[Layout]>) -> Lowered<FunctionId> {
        let key = Specialization {
            item: id,
            shape: shape.clone(),
        };
        if let Some(found) = self.specialized.get(&key) {
            return Ok(*found);
        }
        let function = self.reserve()?;
        self.specialized.insert(key, function);
        self.waiting.push_back(Waiting {
            id: function,
            item: id,
            shape,
        });
        Ok(function)
    }

    /// The next copy of a generic function that is not lowered yet.
    pub(crate) fn next_waiting(&mut self) -> Option<Waiting> {
        self.waiting.pop_front()
    }
}

/// Whether every call that ends the function by calling it again passes its own type parameters
/// on as they are, so that every round has the same shape. A function whose rounds can have
/// other shapes keeps one copy with a word about types.
pub(crate) fn tail_calls_keep_types(function: &Function) -> bool {
    for id in function.body.tail_calls(function.id) {
        let Expr::Call { used, .. } = &function.body.expressions[id] else {
            return false;
        };
        if used.types.len() != function.type_parameters.len() {
            return false;
        }
        for (name, ty) in function.type_parameters.iter().zip(&used.types) {
            let own = Ty::Parameter(name.clone());
            if *ty != own && *ty != Ty::Row(Box::new([own])) {
                return false;
            }
        }
    }
    true
}

impl Context<'_> {
    /// The shape of these types, if the layouts of all are known now.
    pub(crate) fn shape_of_types(
        &self,
        types: &[Ty],
        scope: &crate::types::TypeScope,
    ) -> Lowered<Option<Box<[Layout]>>> {
        let mut layouts = Vec::with_capacity(types.len());
        for ty in types {
            layouts.push(self.layout_of(ty, scope)?);
        }
        Ok(key_of(&layouts))
    }

    /// The copy of a function for the layouts of these type arguments, when it can have one, or
    /// the one function for all shapes.
    pub(crate) fn specialized_for(
        &mut self,
        function: ItemId,
        types: &[Ty],
        scope: &crate::types::TypeScope,
    ) -> Lowered<FunctionId> {
        let Some(code) = self.code(function) else {
            return self.function(function);
        };
        if !self.can_specialize(function) || code.type_parameters.len() != types.len() {
            return self.function(function);
        }
        match self.shape_of_types(types, scope)? {
            Some(shape) => self.specialized(function, shape),
            None => self.function(function),
        }
    }

    /// The layouts of the type parameters of an implementation's evidence.
    pub(crate) fn implementation_shape(
        &self,
        implementation: &asterion_core::Implementation,
        types: &[Ty],
        scope: &crate::types::TypeScope,
    ) -> Lowered<Option<Box<[Layout]>>> {
        if types.len() != implementation.type_parameters.len() {
            return Ok(None);
        }
        self.shape_of_types(types, scope)
    }
}
