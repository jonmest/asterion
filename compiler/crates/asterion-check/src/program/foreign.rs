//! Checks functions of foreign code, which the compiler cannot look into.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Foreign, FunctionSignature, ItemKind, ParamId, Signature, SignatureKind};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::context::Context;
use crate::program::shapes::{NoShape, Shape, Shapes};
use crate::types::ty::{Ty, TyId, Types};
use crate::types::written;
use crate::types::written::{FunctionTypes, Source, Written};

/// Checks a function in an `extern` block. All others are fine.
pub(crate) fn check(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    let program = context.program();
    let Some(found) = program.item(item) else {
        return;
    };
    let (ItemKind::ExternFunction(foreign), SignatureKind::Function(function)) =
        (&found.kind, &signature.kind)
    else {
        return;
    };
    if program.modules.is_in_library(item.file) {
        return;
    }
    let mut check = Check {
        item,
        signature,
        context,
        diagnostics,
    };
    if let Some(message) = problem_of_source(foreign) {
        let place = context.name_of(item);
        check
            .diagnostics
            .error(Report::new(SpecRule::FFI_01, place, message));
        return;
    }
    check.effects(function);
    check.types(function);
}

fn problem_of_source(foreign: &Foreign) -> Option<String> {
    match foreign {
        Foreign::JavaScript(Some(file)) if is_next_to_module(file) => None,
        Foreign::JavaScript(_) => Some(
            "only files next to the module are supported yet, as in `extern \"js\" from \
             \"./page.js\"`"
                .to_owned(),
        ),
        Foreign::Intrinsic => Some("only the standard library can use this target".to_owned()),
        Foreign::Other => Some(written::not_supported("`extern` for this target is")),
    }
}

/// Whether this is the path of a file in the folder of the module, or further inside.
fn is_next_to_module(file: &str) -> bool {
    let inside = file.strip_prefix("./");
    inside.is_some_and(|path| {
        let mut parts = path.split('/');
        parts.all(|part| !part.is_empty() && !part.starts_with('.') && !part.contains('\\'))
    })
}

struct Check<'program, 'state> {
    item: ItemId,
    signature: &'state Signature,
    context: &'state Context<'program>,
    diagnostics: &'state mut Diagnostics,
}

impl Check<'_, '_> {
    fn report(&mut self, rule: SpecRule, node: NodeId, message: impl Into<String>) {
        let place = Location::node(self.item, node);
        self.diagnostics.error(Report::new(rule, place, message));
    }

    /// Foreign code knows nothing about the handlers of the program (FFI-22).
    fn effects(&mut self, function: &FunctionSignature) {
        let mut effects = function.effects.effects.iter();
        let other = effects.find(|effect| !self.context.is_io(effect.effect));
        let message = "a foreign function can have only the effect `IO`";
        if let Some(other) = other {
            self.report(SpecRule::FFI_22, other.node, message);
        } else if let Some(variable) = function.effects.variable {
            let generic = self.signature.generics.get(variable.position());
            let node = generic.map_or(NodeId::ROOT, |generic| generic.node);
            self.report(SpecRule::FFI_22, node, message);
        }
    }

    /// Values that come from foreign code are checked while the program runs, which works only for
    /// some types (FFI-23).
    fn types(&mut self, function: &FunctionSignature) {
        let (mut types, found) = read(self.item, self.signature, function, self.context);
        let mut shapes = Shapes {
            context: self.context,
            types: &mut types,
            item: self.item,
            inside: Vec::new(),
        };
        if let Err(problem) = shapes.of(found.result)
            && let Some(what) = problem.what()
        {
            let node = self.signature.types[function.result].node;
            self.report(SpecRule::FFI_23, node, written::not_supported(what));
        }
        for (parameter, ty) in function.parameters.iter().zip(&found.parameters) {
            if let Err(problem) = callback(&mut shapes, *ty)
                && let Some(what) = problem.what()
            {
                let node = self.signature.types[parameter.ty].node;
                self.report(SpecRule::FFI_23, node, written::not_supported(what));
            }
        }
    }
}

/// The types of a foreign function, in which its type parameters stand for themselves.
fn read(
    item: ItemId,
    signature: &Signature,
    function: &FunctionSignature,
    context: &Context<'_>,
) -> (Types, FunctionTypes) {
    let mut types = Types::default();
    let generics = 0..signature.generics.len();
    let parameters = generics.map(|position| types.add(Ty::Param(ParamId::new(position))));
    let parameters: Vec<_> = parameters.collect();
    let source = Source::new(signature, &parameters);
    let found = Written::silent(*context, item, &mut types, |written| {
        written::function_types(written, function, source)
    });
    (types, found)
}

/// What the program checks about a foreign function while it runs (FFI-23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignShapes {
    /// For each parameter that is a function: what the values have to look like that foreign code
    /// calls it with. `None` for the other parameters.
    pub callbacks: Vec<Option<Vec<Shape>>>,
    /// What the result has to look like.
    pub result: Shape,
}

/// What the program checks about a foreign function while it runs. `None` if the declaration has a
/// mistake.
#[must_use]
pub fn shapes_of_foreign(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
) -> Option<ForeignShapes> {
    let SignatureKind::Function(function) = &signature.kind else {
        return None;
    };
    let (mut types, found) = read(item, signature, function, context);
    let mut shapes = Shapes {
        context,
        types: &mut types,
        item,
        inside: Vec::new(),
    };
    let result = shapes.of(found.result).ok()?;
    let mut callbacks = Vec::new();
    for parameter in &found.parameters {
        callbacks.push(callback(&mut shapes, *parameter).ok()?);
    }
    Some(ForeignShapes { callbacks, result })
}

/// What foreign code has to pass to a parameter that is a function. `None` for other parameters.
fn callback(shapes: &mut Shapes<'_, '_>, ty: TyId) -> Result<Option<Vec<Shape>>, NoShape> {
    let Ty::Function(function) = shapes.types.get(ty).clone() else {
        return problem_of_callback(shapes.types, ty).map_or(Ok(None), Err);
    };
    if !is_pure(shapes.types, function.row) {
        return Err(NoShape::Effects);
    }
    let mut parameters = Vec::new();
    for parameter in &function.parameters {
        parameters.push(shapes.of(*parameter)?);
    }
    problem_of_callback(shapes.types, function.result).map_or(Ok(Some(parameters)), Err)
}

fn is_pure(types: &Types, row: TyId) -> bool {
    matches!(types.get(row), Ty::Row(row) if row.effects.is_empty())
}

/// What is not supported yet about a function inside of a value that foreign code gets. Such a
/// function can only get values that were passed to the foreign code, because nothing checks what
/// it is called with.
fn problem_of_callback(types: &Types, ty: TyId) -> Option<NoShape> {
    let content = types.get(ty);
    let Ty::Function(function) = content else {
        let mut parts = content.parts();
        return parts.find_map(|part| problem_of_callback(types, part));
    };
    if !is_pure(types, function.row) {
        return Some(NoShape::Effects);
    }
    let mut parameters = function.parameters.iter();
    let is_passed_on = parameters.all(|ty| matches!(types.get(*ty), Ty::Param(_) | Ty::Error(_)));
    if !is_passed_on {
        return Some(NoShape::NotChecked);
    }
    problem_of_callback(types, function.result)
}
