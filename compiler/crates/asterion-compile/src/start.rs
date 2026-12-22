//! How a program starts.

use asterion_check::{Context, Failures};
use asterion_core::{Failure, Program, Start, Ty};
use asterion_diag::{Diagnostics, Location, ice};
use asterion_span::{ItemId, NodeId};

use crate::code::types::Translation;
use crate::project::Project;

/// The function that the program starts with, and the failures that can leave it.
pub(crate) struct Main {
    function: ItemId,
    failures: Failures,
}

impl Main {
    /// The function `main`.
    pub(crate) fn function(&self) -> ItemId {
        self.function
    }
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
            text: translation.called(&text)?,
        })
    });
    Some(Start {
        function: *function,
        failures: failures.collect::<Option<_>>()?,
    })
}

/// The system effects whose real handler in `main` waits (PRG-11, PRG-13, PRG-16, PRG-17, PRG-18).
pub(crate) fn waiting_effects(program: &Program, context: &Context<'_>) -> Vec<ItemId> {
    let Some(start) = &program.main else {
        return Vec::new();
    };
    let Some(main) = program
        .functions
        .iter()
        .find(|function| function.id == start.function)
    else {
        return Vec::new();
    };
    let named: Vec<ItemId> = main
        .body
        .effects
        .parts()
        .filter_map(|effect| {
            if let Ty::Effect { id, .. } = effect {
                Some(*id)
            } else {
                None
            }
        })
        .collect();
    let waits_with_async = context.async_effect().is_some_and(|id| named.contains(&id));
    let mut effects = Vec::new();
    for effect in [
        context.net_effect(),
        context.http_effect(),
        context.http_server_effect(),
        context.https_server_effect(),
        context.http_setup_effect(),
        context.https_client_effect(),
        context.http_parts_effect(),
        context.postgres_effect(),
        context.kafka_effect(),
    ]
    .into_iter()
    .flatten()
    {
        if named.contains(&effect) {
            effects.push(effect);
        }
    }
    if waits_with_async {
        for effect in [context.files_effect(), context.console_effect()]
            .into_iter()
            .flatten()
        {
            if named.contains(&effect) {
                effects.push(effect);
            }
        }
    }
    effects
}
