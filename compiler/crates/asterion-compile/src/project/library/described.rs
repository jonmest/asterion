//! The Core of the standard library that a program gets.

use asterion_core::{InPlace, Program, Reach};
use asterion_diag::Diagnostics;
use asterion_resolve::{Item, ItemKind, SignatureKind};
use asterion_span::ItemId;

use crate::code::scans::known;
use crate::compilation::Wanted;
use crate::project::library::{Prepared, Written};
use crate::project::lower;

/// What only describes values, and which a program gets whether it uses it or not: traits, the content of
/// types, effects, and the types that implementations choose.
pub(super) struct Described {
    program: Program,
    problems: Vec<Diagnostics>,
}

/// The Core of the library for one program.
pub(crate) struct ForProgram {
    pub(crate) program: Program,
    /// The problems with the code that is in it.
    pub(crate) found: Vec<Diagnostics>,
}

impl Prepared {
    /// The Core of what is in `reach`, in the order of the files. Nobody looked at the rest, whose
    /// mistakes the check of the library itself finds.
    pub(crate) fn core_for(&self, reach: &Reach) -> ForProgram {
        let described = self.described();
        let mut all = ForProgram {
            program: described.program.clone(),
            found: described.problems.clone(),
        };
        for item in self.all_items() {
            if reach.contains(item.id)
                && let Some(written) = self.written(item.id)
            {
                all.found.extend(self.problems_of(written));
                add(&mut all.program, item, &self.code_of(written).program);
            }
        }
        all
    }

    /// The Core of all of it after every step.
    pub(crate) fn core(&self) -> InPlace {
        let mut program = self.described().program.clone();
        for item in self.all_items() {
            if let Some(written) = self.written(item.id) {
                add(&mut program, item, &self.code_of(written).program);
            }
        }
        if let Some(first) = self.first() {
            let implementations = program.implementations.iter();
            let known = self.ask(|asked| known::find(implementations, &asked.context(&first)));
            program.known = known;
        }
        lower::with_steps_for_all(program, Wanted::Program)
    }

    fn described(&self) -> &Described {
        self.described.get_or_init(|| {
            let mut described = Described {
                program: Program::default(),
                problems: Vec::new(),
            };
            for item in self.items(is_described) {
                if let Some(written) = self.written(item.id) {
                    self.describe(written, &mut described);
                }
            }
            let implementations = self.items(|kind| *kind == ItemKind::Impl);
            for item in implementations {
                if self.chooses_types(item.id)
                    && let Some(written) = self.written(item.id)
                {
                    described.problems.extend(self.problems_of(written));
                    let choices = &self.code_of(written).program.declared.choices;
                    let all = &mut described.program.declared.choices;
                    all.extend(choices.iter().cloned());
                }
            }
            described
        })
    }

    /// Adds what a declaration says without its code.
    fn describe<'library>(&'library self, written: Written<'library>, to: &mut Described) {
        let signature = self.signature_of(written);
        to.problems.push(signature.problems.clone());
        let declaration = written.resolved(&signature.value, None);
        self.ask(|asked| {
            let (project, context) = (asked.project, asked.context(&declaration));
            project.describe(&declaration, &context, &mut to.program, &mut to.problems);
        });
    }

    /// Whether the trait of an implementation has types that each implementation chooses (TYP-34).
    fn chooses_types(&self, implementation: ItemId) -> bool {
        let kind = |item| self.signature(item).map(|signature| &signature.kind);
        let Some(SignatureKind::Impl(implementation)) = kind(implementation) else {
            return false;
        };
        let of = implementation.of.ok().and_then(kind);
        matches!(of, Some(SignatureKind::Trait(declared)) if !declared.types.is_empty())
    }
}

/// Whether a program gets what a declaration says also if it does not reach it.
fn is_described(kind: &ItemKind) -> bool {
    matches!(
        kind,
        ItemKind::Trait | ItemKind::TraitFunction { .. } | ItemKind::Type(..) | ItemKind::Effect(_)
    )
}

/// Adds the code of a declaration, and its types if they are not there already.
fn add(program: &mut Program, item: &Item, code: &Program) {
    if !is_described(&item.kind) {
        let types = code.declared.functions.iter();
        program.declared.functions.extend(types.cloned());
    }
    program.functions.extend(code.functions.iter().cloned());
    program.values.extend(&code.values);
    program.foreign.extend(code.foreign.iter().cloned());
    let implementations = code.implementations.iter();
    program.implementations.extend(implementations.cloned());
}
