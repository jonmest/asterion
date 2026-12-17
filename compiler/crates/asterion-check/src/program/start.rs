//! The function that a program starts with.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{FunctionSignature, ItemKind, Primitive, Signature, SignatureKind};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::context::Context;
use crate::types::display::Writer;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::written;
use crate::types::written::{Source, Written};

/// The module that a program starts in, and the name of the function in it (PRG-01).
const MAIN: &str = "main";

/// The function that the program starts with. `None` if the program is a library.
#[must_use]
pub fn main_function(context: &Context<'_>) -> Option<ItemId> {
    let program = context.program();
    let file = program.modules.find(MAIN)?;
    let item = (program.trees)(file).named(program.symbols.intern(MAIN))?;
    (item.kind == ItemKind::Function).then_some(item.id)
}

/// Checks that the program can start with `main`, which nobody calls (PRG-02, PRG-03).
#[must_use]
pub fn check_main(main: ItemId, signature: &Signature, context: &Context<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    let SignatureKind::Function(function) = &signature.kind else {
        return diagnostics;
    };
    let place = context.name_of(main);
    if !signature.generics.is_empty() {
        let message = "`main` cannot have type parameters";
        diagnostics.error(Report::new(SpecRule::PRG_02, place, message));
        return diagnostics;
    }
    if !function.parameters.is_empty() {
        let message = "`main` cannot have parameters";
        diagnostics.error(Report::new(SpecRule::PRG_02, place, message));
    }
    let start = Start {
        context,
        main,
        signature,
        function,
    };
    start.check_types(&mut diagnostics);
    diagnostics
}

/// The signature of `main`.
struct Start<'program, 'context> {
    context: &'context Context<'program>,
    main: ItemId,
    signature: &'context Signature,
    function: &'context FunctionSignature,
}

impl Start<'_, '_> {
    /// Checks the result and the effects.
    fn check_types(&self, diagnostics: &mut Diagnostics) {
        let mut types = Types::default();
        let source = Source::new(&self.signature.types, &[]);
        let result = Written::silent(*self.context, self.main, &mut types, |written| {
            written.ty(self.function.result, source)
        });
        if !matches!(
            types.get(result),
            Ty::Primitive(Primitive::Unit) | Ty::Error(_)
        ) {
            let node = self.signature.types[self.function.result].node;
            let name = self.text(&types, result);
            let message = format!("`main` returns `Unit`, and not `{name}`");
            diagnostics.error(Report::new(SpecRule::PRG_02, self.place(node), message));
        }
        for written in &self.function.effects.effects {
            let effect = Written::silent(*self.context, self.main, &mut types, |all| {
                all.effect(written, source)
            });
            if let Some(report) = self.problem(&types, effect, self.place(written.node)) {
                diagnostics.error(report);
            }
        }
    }

    /// Why `main` cannot have an effect.
    fn problem(&self, types: &Types, effect: TyId, place: Location) -> Option<Report> {
        let Ty::Effect(item, arguments) = types.get(effect) else {
            return None;
        };
        if self.context.is_system_effect(*item) {
            return None;
        }
        if self.context.fail() != Some(*item) {
            let name = self.text(types, effect);
            let message = format!("nothing handles `{name}` outside of `main`");
            let report = Report::new(SpecRule::PRG_03, place, message);
            let note = "the system only handles effects of the standard library, such as `Console` \
                        from `std/console`";
            return Some(report.note(note));
        }
        let error = arguments.first()?;
        if is_shown(types.get(*error)) {
            return None;
        }
        let name = self.text(types, *error);
        let what = format!("ending the program with a failure of type `{name}` is");
        let report = Report::new(SpecRule::PRG_03, place, written::not_supported(&what));
        Some(report.note("catch the failure in `main` with `try`"))
    }

    fn place(&self, node: NodeId) -> Location {
        Location::node(self.main, node)
    }

    fn text(&self, types: &Types, ty: TyId) -> String {
        let writer = Writer {
            context: *self.context,
            generics: &self.signature.generics,
            types,
        };
        writer.text(ty)
    }
}

/// Whether it is clear how to write a value of this type, even without `Display`.
fn is_shown(ty: &Ty) -> bool {
    match ty {
        Ty::Primitive(_) | Ty::Error(_) => true,
        Ty::Named(..)
        | Ty::Param(_)
        | Ty::Tuple(_)
        | Ty::Function(_)
        | Ty::Row(_)
        | Ty::Effect(..)
        | Ty::Variable(_) => false,
    }
}
