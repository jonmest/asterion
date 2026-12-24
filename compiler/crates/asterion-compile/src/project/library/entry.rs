//! What each step made of one declaration of the standard library, once somebody asked for it.

use std::cell::OnceCell;

use asterion_check::Checked;
use asterion_core::Program;
use asterion_diag::Diagnostics;
use asterion_resolve::{Body, Signature};

use crate::project::Resolved;
use crate::project::library::{Prepared, Written};

/// Where a declaration is.
#[derive(Clone, Copy)]
pub(super) struct Place {
    /// The position of its file, where the prelude is the first one.
    pub(super) file: usize,
    /// Its position in the file.
    pub(super) position: usize,
}

/// What a step gave, and the problems that it found.
pub(super) struct Said<T> {
    pub(super) value: T,
    pub(super) problems: Diagnostics,
}

/// The steps on a declaration. Each is empty until somebody needs it.
#[derive(Default)]
pub(super) struct Entry {
    signature: OnceCell<Said<Signature>>,
    body: OnceCell<Box<Said<Option<Body>>>>,
    checked: OnceCell<Box<Said<Option<Checked>>>>,
    code: OnceCell<Box<Code>>,
}

impl Entry {
    /// Whether its code was turned into Core.
    #[cfg(test)]
    pub(super) fn has_code(&self) -> bool {
        self.code.get().is_some()
    }
}

/// A declaration in Core, as a program that has nothing else.
pub(super) struct Code {
    pub(super) program: Program,
    /// What turning it into Core found.
    pub(super) lowering: Vec<Diagnostics>,
}

impl Prepared {
    pub(super) fn signature_of<'library>(
        &'library self,
        written: Written<'library>,
    ) -> &'library Said<Signature> {
        let read = || {
            let mut said = self.read_signature(written);
            self.effect_names.expand(&mut said.value);
            said
        };
        written.entry.signature.get_or_init(read)
    }

    /// The signature as it is written, in which a name can stand for several effects.
    pub(super) fn read_signature<'library>(
        &'library self,
        written: Written<'library>,
    ) -> Said<Signature> {
        let syntax_error = written.file.syntax_error;
        let (value, problems) = self.ask(|asked| {
            asterion_resolve::signature(written.declaration, &asked.names(written), syntax_error)
        });
        Said { value, problems }
    }

    pub(super) fn body_of<'library>(
        &'library self,
        written: Written<'library>,
    ) -> &'library Said<Option<Body>> {
        let syntax_error = written.file.syntax_error;
        let read = || {
            let (mut value, problems) = self.ask(|asked| {
                asterion_resolve::body(written.declaration, &asked.names(written), syntax_error)
            });
            if let Some(body) = &mut value {
                self.effect_names.expand_body(body);
            }
            Box::new(Said { value, problems })
        };
        written.entry.body.get_or_init(read)
    }

    pub(super) fn checked_of<'library>(
        &'library self,
        written: Written<'library>,
    ) -> &'library Said<Option<Checked>> {
        let nothing = || Said {
            value: None,
            problems: Diagnostics::default(),
        };
        let check = || {
            let checked = self.ask(|asked| {
                let resolved = asked.library.resolved(written.declaration.id)?;
                let body = resolved.body?;
                let (item, signature) = (resolved.item, resolved.signature);
                let context = asked.context(&resolved);
                let (code, problems) = asterion_check::check_body(item, signature, body, &context);
                Some(Said {
                    value: Some(code),
                    problems: if body.is_whole {
                        problems
                    } else {
                        Diagnostics::default()
                    },
                })
            });
            Box::new(checked.unwrap_or_else(nothing))
        };
        written.entry.checked.get_or_init(check)
    }

    /// The problems with the types that the signature of a declaration names.
    pub(super) fn check_signature<'library>(
        &'library self,
        resolved: &Resolved<'library>,
    ) -> Diagnostics {
        self.ask(|asked| {
            let context = asked.context(resolved);
            asterion_check::check_signature(resolved.item, resolved.signature, &context)
        })
    }

    pub(super) fn code_of<'library>(&'library self, written: Written<'library>) -> &'library Code {
        let make = || {
            let mut program = Program::default();
            // Code with a mistake has no Core.
            let has_errors = self.problems_before(written).any(Diagnostics::has_errors);
            let lowering = if has_errors {
                Vec::new()
            } else {
                self.lower(written, &mut program)
            };
            Box::new(Code { program, lowering })
        };
        written.entry.code.get_or_init(make)
    }

    /// The problems that the steps before Core found in a declaration.
    fn problems_before<'library>(
        &'library self,
        written: Written<'library>,
    ) -> impl Iterator<Item = &'library Diagnostics> {
        let (signature, body) = (self.signature_of(written), self.body_of(written));
        let checked = self.checked_of(written);
        [&signature.problems, &body.problems, &checked.problems].into_iter()
    }

    /// The problems that the steps up to Core found in a declaration.
    pub(super) fn problems_of<'library>(
        &'library self,
        written: Written<'library>,
    ) -> Vec<Diagnostics> {
        let lowering = &self.code_of(written).lowering;
        let all = self.problems_before(written).chain(lowering);
        all.filter(|found| !found.is_empty()).cloned().collect()
    }

    /// Adds a declaration to `program`, and returns the problems with that.
    fn lower<'library>(
        &'library self,
        written: Written<'library>,
        program: &mut Program,
    ) -> Vec<Diagnostics> {
        self.ask(|asked| {
            let Some(resolved) = asked.library.resolved(written.declaration.id) else {
                return Vec::new();
            };
            let checked = asked.library.checked_of(written).value.as_ref();
            let find = move |_| checked;
            let lowered = asked
                .project
                .lower(asked.known, &[resolved], &find, program);
            lowered.found
        })
    }
}
