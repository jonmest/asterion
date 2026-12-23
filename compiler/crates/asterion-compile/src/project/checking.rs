//! Checks the types of the declarations.

use asterion_check::{Checked, Context, Implementations};
use asterion_diag::Diagnostics;
use asterion_resolve::{Names, Signature};
use asterion_span::{ItemId, UnorderedMap};

use crate::project::Resolved;

/// What the checker found out about each declaration with code.
pub(crate) type CheckedCode = UnorderedMap<ItemId, Checked>;

/// Finds what the checker found out about a declaration.
pub(crate) type FindChecked<'program> = dyn Fn(ItemId) -> Option<&'program Checked> + 'program;

/// What the checker needs to know about the whole program.
#[derive(Clone, Copy)]
pub(crate) struct Known<'program> {
    pub(crate) program: asterion_resolve::Program<'program>,
    pub(crate) signatures: &'program dyn Fn(ItemId) -> Option<&'program Signature>,
    pub(crate) implementations: &'program Implementations,
}

impl<'program> Known<'program> {
    /// What the checker can ask while it looks at a declaration.
    pub(crate) fn context(&self, declaration: &Resolved<'program>) -> Context<'program> {
        Context {
            names: Names {
                program: self.program,
                own: declaration.own,
                prelude: declaration.prelude,
            },
            signatures: self.signatures,
            implementations: self.implementations,
        }
    }
}

/// Checks the types of each declaration.
pub(crate) fn check_code<'program>(
    known: Known<'program>,
    declarations: &[Resolved<'program>],
    found: &mut Vec<Diagnostics>,
) -> CheckedCode {
    let mut checked = CheckedCode::default();
    for declaration in declarations {
        let context = known.context(declaration);
        let (item, signature) = (declaration.item, declaration.signature);
        found.push(asterion_check::check_signature(item, signature, &context));
        if let Some(body) = declaration.body {
            let (code, problems) = asterion_check::check_body(item, signature, body, &context);
            if body.is_whole {
                found.push(problems);
            }
            checked.insert(item, code);
        }
    }
    checked
}

/// Checks what can only be seen by looking at all declarations together.
pub(crate) fn check_together<'program>(
    known: Known<'program>,
    declarations: &[Resolved<'program>],
    checked: &FindChecked<'program>,
    found: &mut Vec<Diagnostics>,
) {
    let Some(last) = declarations.last() else {
        return;
    };
    let context = known.context(last);
    let items = declarations.iter().map(|declaration| declaration.item);
    let items: Vec<_> = items.collect();
    found.push(asterion_check::endless_types(&items, &context, checked));
    found.push(asterion_check::circular_values(&items, &context, checked));
}

/// Which types have which traits.
pub(crate) fn implementations(declarations: &[Resolved<'_>]) -> Implementations {
    let all = declarations.iter();
    Implementations::new(all.map(|declaration| (declaration.item, declaration.signature)))
}

/// The signature of each declaration.
pub(crate) fn signatures<'program>(
    declarations: &[Resolved<'program>],
) -> UnorderedMap<ItemId, &'program Signature> {
    let mut signatures = UnorderedMap::default();
    for declaration in declarations {
        signatures.insert(declaration.item, declaration.signature);
    }
    signatures
}

/// Whether one of the problems is an error.
pub(crate) fn has_errors(found: &[Diagnostics]) -> bool {
    found.iter().any(Diagnostics::has_errors)
}
