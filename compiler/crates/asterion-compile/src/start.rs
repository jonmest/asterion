//! How a program starts.

use asterion_check::{Context, Failures};
use asterion_core::{Failure, Start, Used};
use asterion_diag::{Diagnostics, Location, ice};
use asterion_span::{ItemId, NodeId};

use crate::code::types::Translation;
use crate::project::Project;

/// The function that the program starts with, and the failures that can leave it.
pub(crate) struct Main {
    function: ItemId,
    failures: Failures,
}

/// Finds the function that the program starts with, and checks it. Returns `None` if there is none.
pub(crate) fn check(context: &Context<'_>, found: &mut Vec<Diagnostics>) -> Option<Main> {
    let function = asterion_check::main_function(context)?;
    let signature = (context.signatures)(function)?;
    let (failures, problems) = asterion_check::check_main(function, signature, context);
    found.push(problems);
    Some(Main { function, failures })
}

/// Turns the start of a program without mistakes into Core.
pub(crate) fn lower(
    project: &Project<'_>,
    main: &Main,
    context: &Context<'_>,
    found: &mut Vec<Diagnostics>,
) -> Option<Start> {
    let start = in_core(project, main, context);
    if start.is_none() {
        let mut problems = Diagnostics::default();
        let place = Location::node(main.function, NodeId::ROOT);
        let _error = ice!(problems, place, "a failure of `main` is not in Core");
        found.push(problems);
    }
    start
}

fn in_core(
    project: &Project<'_>,
    Main { function, failures }: &Main,
    context: &Context<'_>,
) -> Option<Start> {
    let translation = Translation {
        project,
        context,
        generics: &[],
        needs: &[],
        types: &failures.types,
    };
    let failures = failures.all.iter().map(|failure| {
        let text = asterion_check::called(&failure.text, context)?;
        Some(Failure {
            effect: translation.ty(failure.effect)?,
            text: Used {
                function: text.item,
                types: translation.all(&text.arguments)?,
                evidence: translation.all_evidence(&text.evidence)?,
                member: None,
            },
        })
    });
    Some(Start {
        function: *function,
        failures: failures.collect::<Option<_>>()?,
    })
}
