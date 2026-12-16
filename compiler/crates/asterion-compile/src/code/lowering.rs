//! The state while the code of one declaration becomes Core.

use asterion_check::{Checked, Ty};
use asterion_core::{Pattern, PatternId, Variable, VariableId};
use asterion_diag::{Diagnostics, ErrorReported, Location, ice};
use asterion_resolve::{Body, ExprId, LocalId, Primitive};
use asterion_span::{Anchor, Arena, ItemId, NodeId, UnorderedMap};

use crate::project::Project;

/// The code of a declaration, and what is known about it.
#[derive(Clone, Copy)]
pub(crate) struct Code<'program> {
    pub(crate) item: ItemId,
    pub(crate) project: &'program Project<'program>,
    pub(crate) body: &'program Body,
    pub(crate) checked: &'program Checked,
}

impl<'program> Code<'program> {
    /// The type of an expression.
    pub(crate) fn ty(&self, id: ExprId) -> Option<&'program Ty> {
        let ty = self.checked.expressions.get(&id)?;
        Some(self.checked.types.get(*ty))
    }
}

pub(crate) struct Lowering<'program, 'diagnostics> {
    pub(crate) code: Code<'program>,
    pub(crate) expressions: Arena<asterion_core::Expr>,
    pub(crate) patterns: Arena<Pattern>,
    variables: Arena<Variable>,
    /// The variables in Core for those in the code.
    known: UnorderedMap<LocalId, VariableId>,
    diagnostics: &'diagnostics mut Diagnostics,
}

/// Turns the code of a function or test into Core. Fails only if there is a bug in the compiler.
pub(crate) fn body(
    code: Code<'_>,
    diagnostics: &mut Diagnostics,
) -> Result<asterion_core::Body, ErrorReported> {
    let mut lowering = Lowering {
        code,
        expressions: Arena::default(),
        patterns: Arena::default(),
        variables: Arena::default(),
        known: UnorderedMap::default(),
        diagnostics,
    };
    let mut parameters = Vec::new();
    for parameter in &code.body.parameters {
        parameters.push(lowering.declare(*parameter)?);
    }
    let value = lowering.expr(code.body.value)?;
    Ok(asterion_core::Body {
        expressions: lowering.expressions,
        patterns: lowering.patterns,
        variables: lowering.variables,
        parameters,
        value,
    })
}

impl Lowering<'_, '_> {
    /// Adds a variable of the code to Core.
    pub(crate) fn declare(&mut self, local: LocalId) -> Result<VariableId, ErrorReported> {
        let declared = self.code.body.locals[local];
        let name = self.code.project.text(declared.name);
        let checked = self.code.checked;
        let ty = checked.locals.get(&local).map(|ty| checked.types.get(*ty));
        let variable = self.variable(name, ty, declared.node)?;
        self.known.insert(local, variable);
        Ok(variable)
    }

    /// Adds a variable to Core.
    pub(crate) fn variable(
        &mut self,
        name: String,
        ty: Option<&Ty>,
        node: NodeId,
    ) -> Result<VariableId, ErrorReported> {
        let ty = ty.and_then(core_type);
        let ty = ty.ok_or_else(|| self.broken(node, "a variable has no type in Core"))?;
        Ok(self.variables.alloc(Variable { name, ty }))
    }

    /// A pattern that keeps the value in a variable, if there is one.
    pub(crate) fn keep(&mut self, variable: Option<VariableId>) -> PatternId {
        let pattern = variable.map_or(Pattern::Any, |id| Pattern::Variable(id, None));
        self.patterns.alloc(pattern)
    }

    pub(crate) fn known(
        &mut self,
        local: LocalId,
        node: NodeId,
    ) -> Result<VariableId, ErrorReported> {
        let known = self.known.get(&local).copied();
        known.ok_or_else(|| self.broken(node, "a variable is used before it is declared"))
    }

    pub(crate) fn node(&self, id: ExprId) -> NodeId {
        self.code.body.expressions[id].node
    }

    /// Reports a bug in the compiler.
    pub(crate) fn broken(&mut self, node: NodeId, message: &str) -> ErrorReported {
        let item = self.code.item;
        let place = Location::Node(Anchor { item, node });
        ice!(self.diagnostics, place, "{message}")
    }
}

/// The same type in Core, if it is there already.
fn core_type(ty: &Ty) -> Option<asterion_core::Ty> {
    let Ty::Primitive(primitive) = ty else {
        return None;
    };
    match primitive {
        Primitive::Bool => Some(asterion_core::Ty::Bool),
        Primitive::String => Some(asterion_core::Ty::String),
        Primitive::Unit => Some(asterion_core::Ty::Unit),
        Primitive::Never => Some(asterion_core::Ty::Never),
        Primitive::I8
        | Primitive::I16
        | Primitive::I32
        | Primitive::I64
        | Primitive::U8
        | Primitive::U16
        | Primitive::U32
        | Primitive::U64
        | Primitive::Usize
        | Primitive::F32
        | Primitive::F64
        | Primitive::Char => integer(*primitive).map(asterion_core::Ty::Integer),
    }
}

/// The same type for whole numbers in Core.
pub(crate) fn integer(primitive: Primitive) -> Option<asterion_core::Integer> {
    use asterion_core::Integer;

    match primitive {
        Primitive::I8 => Some(Integer::I8),
        Primitive::I16 => Some(Integer::I16),
        Primitive::I32 => Some(Integer::I32),
        Primitive::I64 => Some(Integer::I64),
        Primitive::U8 => Some(Integer::U8),
        Primitive::U16 => Some(Integer::U16),
        Primitive::U32 => Some(Integer::U32),
        Primitive::U64 => Some(Integer::U64),
        Primitive::Usize => Some(Integer::Usize),
        Primitive::F32
        | Primitive::F64
        | Primitive::Bool
        | Primitive::Char
        | Primitive::String
        | Primitive::Unit
        | Primitive::Never => None,
    }
}
