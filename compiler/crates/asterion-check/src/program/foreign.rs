//! Checks functions of foreign code, which the compiler cannot look into.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Foreign, FunctionSignature, ItemKind, Signature, SignatureKind};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker;
use crate::context::Context;
use crate::program::shapes::{Shape, Shapes, Way};
use crate::types::ty::Types;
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
    let passed = check.types(function);
    check.effects(function, &passed);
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

    /// Foreign code knows nothing about the handlers of the program, but the functions that it gets
    /// use those around the call (FFI-22, FFI-27). `passed` are the effects of these functions.
    fn effects(&mut self, function: &FunctionSignature, passed: &[ItemId]) {
        let mut effects = function.effects.effects.iter();
        let waits = self.context.async_effect();
        let allowed = |effect: ItemId| {
            self.context.is_io(effect) || waits == Some(effect) || passed.contains(&effect)
        };
        let other = effects.find(|effect| !allowed(effect.effect));
        if let Some(other) = other {
            let message = "a foreign function can have only the effects `IO` and `Async`, and the \
                           effects of the functions that it passes to foreign code";
            self.report(SpecRule::FFI_22, other.node, message);
        } else if let Some(variable) = function.effects.variable {
            let generic = self.signature.generics.get(variable.position());
            let node = generic.map_or(NodeId::ROOT, |generic| generic.node);
            let message = "type parameters for effects in foreign functions are";
            self.report(SpecRule::FFI_27, node, written::not_supported(message));
        }
    }

    /// Values that come from foreign code are checked while the program runs, which works only for
    /// some types (FFI-23). Returns the effects of the functions that go to foreign code.
    fn types(&mut self, function: &FunctionSignature) -> Vec<ItemId> {
        let (mut types, found) = read(self.item, self.signature, function, self.context);
        let parameters = &found.parameters;
        let mut shapes = Shapes::new(self.context, &mut types, self.item, parameters, found.row);
        if let Err(problem) = shapes.of(found.result, Way::In)
            && let Some(message) = problem.message()
        {
            let node = self.signature.types[function.result].node;
            self.report(problem.rule(), node, message);
        }
        for (parameter, ty) in function.parameters.iter().zip(&found.parameters) {
            if let Err(problem) = shapes.of(*ty, Way::Out)
                && let Some(message) = problem.message()
            {
                let node = self.signature.types[parameter.ty].node;
                self.report(problem.rule(), node, message);
            }
        }
        shapes.passed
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
    let parameters = checker::own_parameters(item, signature, context, &mut types);
    let source = Source::new(signature, &parameters);
    let found = Written::silent(*context, item, &mut types, |written| {
        written::function_types(written, function, source)
    });
    (types, found)
}

/// What the program checks about a foreign function while it runs (FFI-23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignShapes {
    /// What the values of the parameters look like in foreign code.
    pub parameters: Vec<Shape>,
    /// What the result has to look like.
    pub result: Shape,
    /// The shapes of the types that contain themselves, which [`Shape::Defined`] refers to.
    pub defined: Vec<Shape>,
    /// Whether it returns a promise, which the program waits for (FFI-12).
    pub waits: bool,
}

impl ForeignShapes {
    /// Shapes that check nothing, for a declaration with a mistake.
    #[must_use]
    pub fn unchecked(parameters: usize) -> Self {
        Self {
            parameters: vec![Shape::Unchecked; parameters],
            result: Shape::Unchecked,
            defined: Vec::new(),
            waits: false,
        }
    }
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
    let mut shapes = Shapes::new(context, &mut types, item, &found.parameters, found.row);
    let result = shapes.of(found.result, Way::In).ok()?;
    let mut parameters = Vec::new();
    for parameter in &found.parameters {
        parameters.push(shapes.of(*parameter, Way::Out).ok()?);
    }
    let defined = shapes
        .defined
        .into_iter()
        .map(|definition| definition.shape);
    let defined = defined.collect::<Option<Vec<_>>>()?;
    let waits = context.async_effect().is_some_and(|waits| {
        let mut effects = function.effects.effects.iter();
        effects.any(|effect| effect.effect == waits)
    });
    Some(ForeignShapes {
        parameters,
        result,
        defined,
        waits,
    })
}
