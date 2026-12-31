//! The state while the code of one declaration becomes Core.

use asterion_check::{Checked, Context, Need, Ty, TyId};
use asterion_core::{Expr, Holds, LoopId, Pattern, Step, Variable, VariableId};
use asterion_diag::{Diagnostics, ErrorReported, Location, ice};
use asterion_resolve::{
    Body, ExprId, Generic, LocalId, Mutability, PackageId, SignatureKind, TypeDefinition, TypeRef,
};
use asterion_span::{Anchor, Arena, FileId, ItemId, NodeId, UnorderedMap, UnorderedSet};

use crate::code::effects::answers::{Answering, End};
use crate::code::effects::failures::Kept;
use crate::code::effects::handlers::Handler;
use crate::code::effects::streams::Around;
use crate::code::scans::coverage;
use crate::code::scans::unsupported;
use crate::code::text::packed::{self, Contents};
use crate::code::types::Translation;
use crate::project::Project;

/// The code of a declaration, and what is known about it.
#[derive(Clone, Copy)]
pub(crate) struct Code<'code, 'program> {
    pub(crate) item: ItemId,
    pub(crate) project: &'code Project<'code>,
    /// The type parameters of the declaration, and then those of the clauses in its code.
    pub(crate) generics: &'code [Generic],
    pub(crate) context: &'code Context<'program>,
    /// What its type parameters have to implement, and then what those of clauses have to.
    pub(crate) needs: &'code [Need],
    pub(crate) body: &'code Body,
    pub(crate) checked: &'code Checked,
    /// The number of its first point, if its coverage is asked for (CMD-03).
    pub(crate) first_point: Option<usize>,
}

impl<'code, 'program> Code<'code, 'program> {
    /// The type of an expression.
    pub(crate) fn ty(&self, id: ExprId) -> Option<&'code Ty> {
        let ty = self.checked.expressions.get(&id)?;
        Some(self.checked.types.get(*ty))
    }

    pub(crate) fn translation(&self) -> Translation<'code, 'program> {
        Translation {
            project: self.project,
            context: self.context,
            generics: self.generics,
            needs: self.needs,
            types: &self.checked.types,
        }
    }

    /// What a type consists of.
    pub(crate) fn definition(&self, ty: ItemId) -> Option<&'program TypeDefinition> {
        match &(self.context.signatures)(ty)?.kind {
            SignatureKind::Type(definition, _) => Some(definition),
            SignatureKind::Function(_)
            | SignatureKind::Effect(_)
            | SignatureKind::Const(_)
            | SignatureKind::Trait(_)
            | SignatureKind::Impl(_)
            | SignatureKind::Test
            | SignatureKind::EffectName(_)
            | SignatureKind::TraitName(_)
            | SignatureKind::Unsupported => None,
        }
    }
}

/// The Core of a body, and where its parts are in the code.
pub(crate) struct Lowered {
    pub(crate) body: asterion_core::Body,
    pub(crate) places: Places,
    /// Where each of its points is.
    pub(crate) points: Vec<NodeId>,
}

/// The place in the code of each loop, assignment, and read in Core. Core has none (ARC-03).
pub(crate) type Places = UnorderedMap<asterion_core::ExprId, NodeId>;

pub(crate) struct Lowering<'code, 'program> {
    pub(crate) code: Code<'code, 'program>,
    pub(crate) expressions: Arena<Expr>,
    pub(crate) patterns: Arena<Pattern>,
    pub(crate) variables: Arena<Variable>,
    /// The variables in Core for those in the code.
    known: UnorderedMap<LocalId, VariableId>,
    /// What reads the places of the assignments around the code that calculate (EXP-54).
    pub(crate) current: UnorderedMap<ExprId, asterion_core::ExprId>,
    /// The handlers of `handle` around the code, in the same function or closure. The innermost is
    /// the last one.
    pub(crate) handlers: Vec<Handler>,
    /// The clause around the code, in the same function or closure.
    pub(crate) answering: Answering,
    /// What becomes of the values at the ends of clauses.
    pub(crate) ends: Vec<(ExprId, End)>,
    /// The calls that are lowered and whose failures are kept in a `Result`.
    pub(crate) kept: Vec<Kept>,
    /// The loops around the code. The innermost is the last one.
    pub(crate) loops: Vec<LoopId>,
    pub(crate) loop_count: usize,
    /// The loops through a stream around the code, in the same function or closure. The innermost
    /// is the last one.
    pub(crate) streams: Vec<Around>,
    pub(crate) places: Places,
    /// The code that notes when it is reached.
    pub(crate) pieces: UnorderedSet<ExprId>,
    pub(crate) points: Vec<NodeId>,
    /// The content of packed files, in place of their paths in the code (PRG-54).
    pub(crate) packed: Contents,
    /// The values that an assertion asks something, which are in variables already (MOD-23).
    pub(crate) asked: UnorderedMap<ExprId, VariableId>,
    diagnostics: &'code mut Diagnostics,
}

/// Turns the code of a function or test into Core, unless there is something that is not supported.
pub(crate) fn lower(code: Code<'_, '_>, found: &mut Vec<Diagnostics>) -> Option<Lowered> {
    let mut problems = unsupported::check(&code);
    let packed = packed::contents(&code, &mut problems);
    let is_supported = problems.is_empty();
    let body = is_supported.then(|| body(code, packed, &mut problems));
    found.push(problems);
    body?.ok()
}

/// Turns the code of a function or test into Core. Fails only if there is a bug in the compiler.
pub(crate) fn body(
    code: Code<'_, '_>,
    packed: Contents,
    diagnostics: &mut Diagnostics,
) -> Result<Lowered, ErrorReported> {
    let mut lowering = Lowering {
        code,
        expressions: Arena::default(),
        patterns: Arena::default(),
        variables: Arena::default(),
        known: UnorderedMap::default(),
        current: UnorderedMap::default(),
        asked: UnorderedMap::default(),
        handlers: Vec::new(),
        answering: Answering::default(),
        ends: Vec::new(),
        kept: Vec::new(),
        loops: Vec::new(),
        loop_count: 0,
        streams: Vec::new(),
        places: Places::default(),
        pieces: match code.first_point {
            Some(_) => coverage::pieces(code.body),
            None => UnorderedSet::default(),
        },
        points: Vec::new(),
        packed,
        diagnostics,
    };
    let mut parameters = Vec::new();
    for parameter in &code.body.parameters {
        parameters.push(lowering.declare(*parameter)?);
    }
    let value = lowering.expr(code.body.value)?;
    let effects = lowering.ty(code.checked.row, NodeId::ROOT)?;
    let mut body = asterion_core::Body {
        expressions: lowering.expressions,
        patterns: lowering.patterns,
        variables: lowering.variables,
        parameters,
        effects,
        value,
        places: asterion_core::Places::default(),
    };
    body.places = places_of(code, &body, &lowering.places);
    Ok(Lowered {
        body,
        places: lowering.places,
        points: lowering.points,
    })
}

/// Where the calls of a body are, for the calls that a panic lists. The standard library has no
/// places there, because its lines say nothing to the person who wrote the program (MODE-42).
fn places_of(
    code: Code<'_, '_>,
    body: &asterion_core::Body,
    places: &Places,
) -> asterion_core::Places {
    let item = code.item;
    let file = code.project.file(item.file);
    if file.package == PackageId::LIBRARY {
        return asterion_core::Places::default();
    }
    let home = code.project.file(place_of(code));
    let module = if home.module == "lib" {
        let mut packages = code.project.packages.iter();
        let package = packages.find(|link| link.package == home.package);
        package.and_then(|package| package.name.as_deref())
    } else {
        Some(&*home.module)
    };
    let name = shown_name(module.unwrap_or("main"), &code.project.text(item.name));
    let start = file.line_number(Anchor {
        item,
        node: NodeId::ROOT,
    });
    asterion_core::Places::new(body, name, file.shown.clone(), start, |id| {
        let node = *places.get(&id)?;
        file.line_number(Anchor { item, node })
    })
}

/// The module that others import a function from, or the type that a function of an implementation
/// is for (MOD-34).
fn place_of(code: Code<'_, '_>) -> FileId {
    let modules = code.context.names.program.modules;
    let signature = |item| (code.context.signatures)(item);
    let around = signature(code.item).and_then(|own| own.enclosing.as_ref());
    if let Some(around) = around.and_then(|around| signature(around.item))
        && let SignatureKind::Impl(implementation) = &around.kind
        && let TypeRef::Named(of, _) = &around.types[implementation.target].content
        && of.file == code.item.file
    {
        return modules.place_of(*of);
    }
    modules.place_of(code.item)
}

/// The name of a function, as a panic lists it (MODE-42): with the last part of the name that other
/// code imports its module with, `orders.total`. A function of an implementation has the name of
/// the type before it, `orders.Order.show`. Nothing imports the module `main`, so its functions
/// stand alone, and so does a test, `test "it adds"`.
fn shown_name(module: &str, name: &str) -> String {
    let function = match name.strip_prefix("impl ") {
        Some(name) => name.split_once(" for ").map_or(name, |(_, name)| name),
        None => name,
    };
    let module = module.rsplit('/').next().unwrap_or(module);
    if module == "main" || name.starts_with("test ") {
        return function.to_owned();
    }
    format!("{module}.{function}")
}

/// Parameters that a closure only passes on.
pub(crate) struct PassedOn {
    pub(crate) variables: Box<[VariableId]>,
    pub(crate) arguments: Box<[asterion_core::ExprId]>,
}

impl Lowering<'_, '_> {
    /// Adds a variable of the code to Core.
    pub(crate) fn declare(&mut self, local: LocalId) -> Result<VariableId, ErrorReported> {
        let declared = self.code.body.locals[local];
        let name = self.code.project.text(declared.name);
        let ty = self.code.checked.locals.get(&local).copied();
        let ty = self.ty(ty, declared.node)?;
        let variable = self.variables.alloc(Variable {
            name,
            ty,
            is_mutable: declared.mutability == Mutability::Mutable,
            holds: Holds::Value,
        });
        self.known.insert(local, variable);
        Ok(variable)
    }

    /// Adds a variable to Core that gets its value once.
    pub(crate) fn variable(&mut self, name: String, ty: asterion_core::Ty) -> VariableId {
        self.variables.alloc(Variable {
            name,
            ty,
            is_mutable: false,
            holds: Holds::Value,
        })
    }

    pub(crate) fn is_mutable(&self, variable: VariableId) -> bool {
        self.variables[variable].is_mutable
    }

    /// A step that keeps a value in a variable.
    pub(crate) fn keep(&mut self, variable: VariableId, value: asterion_core::ExprId) -> Step {
        let pattern = self.patterns.alloc(Pattern::Variable(variable, None));
        Step { pattern, value }
    }

    /// Puts steps before an expression, if there are any.
    pub(crate) fn after(&mut self, steps: Vec<Step>, value: Expr) -> Expr {
        if steps.is_empty() {
            return value;
        }
        Expr::Block {
            steps: steps.into(),
            value: self.expressions.alloc(value),
        }
    }

    /// Puts steps before an expression of the code.
    pub(crate) fn after_steps(
        &mut self,
        steps: Vec<Step>,
        value: ExprId,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let value = self.expr(value)?;
        if steps.is_empty() {
            return Ok(value);
        }
        let steps = steps.into();
        Ok(self.expressions.alloc(Expr::Block { steps, value }))
    }

    /// Parameters of a closure that only passes its arguments on.
    pub(crate) fn pass_through(
        &mut self,
        types: impl IntoIterator<Item = asterion_core::Ty>,
    ) -> PassedOn {
        let mut variables = Vec::new();
        let mut arguments = Vec::new();
        for ty in types {
            let variable = self.variable("value".to_owned(), ty);
            variables.push(variable);
            arguments.push(self.expressions.alloc(Expr::Variable(variable)));
        }
        PassedOn {
            variables: variables.into(),
            arguments: arguments.into(),
        }
    }

    /// The same type in Core.
    pub(crate) fn ty(
        &mut self,
        ty: Option<TyId>,
        node: NodeId,
    ) -> Result<asterion_core::Ty, ErrorReported> {
        let ty = ty.and_then(|ty| self.code.translation().ty(ty));
        ty.ok_or_else(|| self.broken(node, "a type is not in Core"))
    }

    /// The type of an expression.
    pub(crate) fn ty_of(&mut self, id: ExprId) -> Result<asterion_core::Ty, ErrorReported> {
        let ty = self.code.checked.expressions.get(&id).copied();
        self.ty(ty, self.node(id))
    }

    /// The variable in Core, if it was declared.
    pub(crate) fn find(&self, local: LocalId) -> Option<VariableId> {
        self.known.get(&local).copied()
    }

    pub(crate) fn known(
        &mut self,
        local: LocalId,
        node: NodeId,
    ) -> Result<VariableId, ErrorReported> {
        self.find(local)
            .ok_or_else(|| self.broken(node, "a variable is used before it is declared"))
    }

    pub(crate) fn node(&self, id: ExprId) -> NodeId {
        self.code.body.expressions[id].node
    }

    /// Reports a bug in the compiler.
    pub(crate) fn broken(&mut self, node: NodeId, message: &str) -> ErrorReported {
        let place = Location::node(self.code.item, node);
        ice!(self.diagnostics, place, "{message}")
    }
}

#[cfg(test)]
mod tests {
    use super::shown_name;

    // [MODE-42]
    #[test]
    fn functions_have_the_names_that_the_program_calls_them_by() {
        assert_eq!(shown_name("shop/orders", "total"), "orders.total");
        assert_eq!(shown_name("main", "total"), "total");
        assert_eq!(shown_name("orders", "test \"it adds\""), "test \"it adds\"");
        let shown = shown_name("orders", "impl Show for Order.show");
        assert_eq!(shown, "orders.Order.show");
    }
}
