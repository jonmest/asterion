//! Checks functions of foreign code, which the compiler cannot look into.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Foreign, FunctionSignature, ItemKind, ParamId, Signature, SignatureKind};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::context::Context;
use crate::program::shapes::{Shape, Shapes};
use crate::types::ty::{Ty, TyId, Types};
use crate::types::written;
use crate::types::written::{Source, Written};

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
        let mut types = Types::default();
        let generics = 0..self.signature.generics.len();
        let parameters = generics.map(|position| types.add(Ty::Param(ParamId::new(position))));
        let parameters: Vec<_> = parameters.collect();
        let source = Source::new(self.signature, &parameters);
        let found = Written::silent(*self.context, self.item, &mut types, |written| {
            written::function_types(written, function, source)
        });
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
            if let Some(problem) = problem_of_callback(&types, *ty) {
                let node = self.signature.types[parameter.ty].node;
                let message = written::not_supported(problem);
                self.report(SpecRule::FFI_23, node, message);
            }
        }
    }
}

/// What the result of a foreign function has to look like, which the program checks while it runs
/// (FFI-23). `None` if the declaration has a mistake.
#[must_use]
pub fn result_of_foreign(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
) -> Option<Shape> {
    let SignatureKind::Function(function) = &signature.kind else {
        return None;
    };
    let mut types = Types::default();
    let generics = 0..signature.generics.len();
    let parameters = generics.map(|position| types.add(Ty::Param(ParamId::new(position))));
    let parameters: Vec<_> = parameters.collect();
    let source = Source::new(signature, &parameters);
    let result = Written::silent(*context, item, &mut types, |written| {
        written.ty(function.result, source)
    });
    let mut shapes = Shapes {
        context,
        types: &mut types,
        item,
        inside: Vec::new(),
    };
    shapes.of(result).ok()
}

/// What is not supported yet about a function that foreign code can call. It can only pass on values
/// that it got, because their type is a type parameter, so it cannot look into them.
fn problem_of_callback(types: &Types, ty: TyId) -> Option<&'static str> {
    let content = types.get(ty);
    let Ty::Function(function) = content else {
        let mut parts = content.parts();
        return parts.find_map(|part| problem_of_callback(types, part));
    };
    let is_pure = matches!(types.get(function.row), Ty::Row(row) if row.effects.is_empty());
    if !is_pure {
        return Some("effects in functions that foreign code calls are");
    }
    let mut parameters = function.parameters.iter();
    let is_passed_on = parameters.all(|ty| matches!(types.get(*ty), Ty::Param(_) | Ty::Error(_)));
    if !is_passed_on {
        return Some("values that foreign code creates are");
    }
    problem_of_callback(types, function.result)
}
