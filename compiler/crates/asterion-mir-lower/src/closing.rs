//! Which types have something in their values that is closed as soon as nobody has it any more (decision 0121).

use asterion_core::{Definition, Ty};
use asterion_span::ItemId;

use crate::context::Context;
use crate::problem::Lowered;

/// How many type parameters code can have, as each has two bits in a word (`asterion_abi::CLOSES`).
pub(crate) const MOST_TYPES: usize = 32;

/// Whether something in the values of a type can be closed as soon as nobody has it any more: what the runtime library
/// holds, such as a file or a connection, and what a function captured. Tasks and channels are functions too. A type
/// parameter can stand for such a type.
pub(crate) fn closes(context: &Context<'_>, ty: &Ty) -> Lowered<bool> {
    let mut search = Search {
        context,
        seen: Vec::new(),
    };
    search.closes(ty, Parameters::Anything)
}

/// What the type parameters in a type stand for.
#[derive(Clone, Copy)]
enum Parameters {
    /// Types that nobody knows here.
    Anything,
    /// The type is in a declaration, and the arguments for its type parameters are looked at where it is used.
    LookedAt,
}

struct Search<'context> {
    context: &'context Context<'context>,
    /// The declarations that were looked at.
    seen: Vec<ItemId>,
}

impl Search<'_> {
    fn closes(&mut self, ty: &Ty, parameters: Parameters) -> Lowered<bool> {
        match ty {
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::Unit
            | Ty::Never
            | Ty::String
            | Ty::Row(_)
            | Ty::Effect { .. } => Ok(false),
            // What an implementation chooses is not among the arguments.
            Ty::Function { .. } | Ty::Associated(_) => Ok(true),
            Ty::Parameter(_) => Ok(matches!(parameters, Parameters::Anything)),
            Ty::Array(element) => self.closes(element, parameters),
            Ty::Tuple(parts) => self.any(parts.iter(), parameters),
            Ty::Named { id, arguments, .. } => {
                Ok(self.any(arguments.iter(), parameters)? || self.declared(*id)?)
            }
        }
    }

    /// `closes` for what a declaration says of its values.
    fn declared(&mut self, id: ItemId) -> Lowered<bool> {
        if self.context.is_held(id)? {
            return Ok(true);
        }
        if self.seen.contains(&id) {
            return Ok(false);
        }
        self.seen.push(id);
        let inside = Parameters::LookedAt;
        match &self.context.declaration(id)?.definition {
            Definition::Record(fields) => self.any(fields.iter().map(|field| &field.ty), inside),
            Definition::Sum(variants) => {
                let fields = variants.iter().flat_map(|variant| &variant.fields);
                self.any(fields.map(|field| &field.ty), inside)
            }
            Definition::Wrapper(inner) => self.closes(inner, inside),
        }
    }

    fn any<'ty>(
        &mut self,
        types: impl Iterator<Item = &'ty Ty>,
        parameters: Parameters,
    ) -> Lowered<bool> {
        for ty in types {
            if self.closes(ty, parameters)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
