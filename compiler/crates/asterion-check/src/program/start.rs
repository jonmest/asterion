//! The function that a program starts with.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{FunctionSignature, ItemKind, Primitive, Signature, SignatureKind};
use asterion_span::{ItemId, NodeId, UnorderedMap};
use asterion_spec::SpecRule;

use crate::checked::{Checked, Use};
use crate::context::Context;
use crate::traits::contents;
use crate::traits::search;
use crate::traits::search::Search;
use crate::types::display::Writer;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::unify::Unifier;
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

/// The failures that can leave `main`.
#[derive(Debug, Default)]
pub struct Failures {
    /// The types in them.
    pub types: Types,
    /// All of them, in the order of the code.
    pub all: Vec<Failure>,
}

/// A failure that can leave `main`.
#[derive(Debug)]
pub struct Failure {
    /// The effect, such as `Fail[String]`.
    pub effect: TyId,
    /// The function that writes the failure as text.
    pub text: Use,
}

/// Checks that the program can start with `main`, which nobody calls (PRG-02, PRG-03). `checked` is
/// what was found out about its code.
#[must_use]
pub fn check_main(
    main: ItemId,
    signature: &Signature,
    checked: Option<&Checked>,
    context: &Context<'_>,
) -> (Failures, Diagnostics) {
    let mut diagnostics = Diagnostics::default();
    let SignatureKind::Function(function) = &signature.kind else {
        return (Failures::default(), diagnostics);
    };
    let place = context.name_of(main);
    if !signature.generics.is_empty() {
        let message = "`main` cannot have type parameters";
        diagnostics.error(Report::new(SpecRule::PRG_02, place, message));
        return (Failures::default(), diagnostics);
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
        found: checked.filter(|_| context.program().modules.leaves_out_effects(main.file)),
    };
    let failures = start.check_types(&mut diagnostics);
    (failures, diagnostics)
}

/// Replaces the variables that are left after the search for `Display`. Returns `None` if a type is
/// too large for that.
fn finished(unifier: &Unifier, failures: Vec<Failure>) -> Option<Failures> {
    let mut types = Types::default();
    let mut done = UnorderedMap::default();
    let mut finish = |ty| unifier.finish(ty, &mut types, &mut done, 0);
    let mut all = Vec::new();
    for Failure { effect, text } in failures {
        let arguments = text.arguments.iter().map(|ty| finish(*ty));
        let arguments = arguments.collect::<Result<_, _>>().ok()?;
        let evidence = text.evidence.into_iter();
        let evidence = evidence.map(|evidence| contents::finish_evidence(evidence, &mut finish));
        let evidence = evidence.collect::<Result<_, _>>().ok()?;
        let effect = finish(effect).ok()?;
        let text = Use {
            arguments,
            evidence,
            ..text
        };
        all.push(Failure { effect, text });
    }
    Some(Failures { types, all })
}

/// The signature of `main`.
struct Start<'program, 'context> {
    context: &'context Context<'program>,
    main: ItemId,
    signature: &'context Signature,
    function: &'context FunctionSignature,
    /// What the checker found out about its code, if its effects are not written.
    found: Option<&'context Checked>,
}

impl Start<'_, '_> {
    /// Checks the result and the effects.
    fn check_types(&self, diagnostics: &mut Diagnostics) -> Failures {
        let mut unifier = Unifier::default();
        let types = &mut unifier.types;
        let source = Source::new(self.signature, &[]);
        let result = Written::silent(*self.context, self.main, types, |written| {
            written.ty(self.function.result, source)
        });
        let is_exit_code = matches!(
            types.get(result),
            Ty::Named(id, arguments)
                if self.context.prelude_type("ExitCode") == Some(*id)
                    && arguments.is_empty()
        );
        if !matches!(
            types.get(result),
            Ty::Primitive(Primitive::Unit) | Ty::Error(_)
        ) && !is_exit_code
        {
            let node = self.signature.types[self.function.result].node;
            let name = self.text(types, result);
            let message = format!("`main` returns `Unit`, and not `{name}`");
            diagnostics.error(Report::new(SpecRule::PRG_02, self.place(node), message));
        }
        let mut all = Vec::new();
        if let Some(found) = self.found {
            unifier.types.clone_from(&found.types);
            let row = found.row.map(|row| found.types.get(row));
            for effect in row.into_iter().flat_map(Ty::parts) {
                let place = self.context.name_of(self.main);
                all.extend(self.leaves(&mut unifier, effect, place, diagnostics));
            }
        }
        for written in &self.function.effects.effects {
            let types = &mut unifier.types;
            let effect = Written::silent(*self.context, self.main, types, |all| {
                all.effect(written, source)
            });
            let place = self.place(written.node);
            all.extend(self.leaves(&mut unifier, effect, place, diagnostics));
        }
        finished(&unifier, all).unwrap_or_else(|| {
            let place = self.context.name_of(self.main);
            diagnostics.error(Report::new(SpecRule::ARC_20, place, search::TOO_LARGE));
            Failures::default()
        })
    }

    /// How an effect leaves `main` if it is a failure. Reports effects that `main` cannot have.
    fn leaves(
        &self,
        unifier: &mut Unifier,
        effect: TyId,
        place: Location,
        diagnostics: &mut Diagnostics,
    ) -> Option<Failure> {
        let Ty::Effect(item, arguments) = unifier.types.get(effect).clone() else {
            return None;
        };
        if self.context.is_system_effect(item) {
            return None;
        }
        if self.context.fail() != Some(item) {
            let name = self.text(&unifier.types, effect);
            let message = format!("nothing handles `{name}` outside of `main`");
            let report = Report::new(SpecRule::PRG_03, place, message);
            let help = "the system only handles effects of the standard library, such as `Console` \
                        from `std/console`";
            diagnostics.error(report.note(help));
            return None;
        }
        let error = arguments.first().copied()?;
        if let Some(text) = self.display(unifier, error) {
            return Some(Failure { effect, text });
        }
        let name = self.text(&unifier.types, error);
        let message = format!(
            "a failure of type `{name}` cannot end the program, because `{name}` does not implement \
             `Display`"
        );
        let report = Report::new(SpecRule::PRG_03, place, message);
        diagnostics.error(report.note("catch the failure in `main` with `try`"));
        None
    }

    /// The function that writes a value as text.
    fn display(&self, unifier: &mut Unifier, ty: TyId) -> Option<Use> {
        let item = self.context.function_in_prelude("Display", "display")?;
        let display = (self.context.signatures)(item)?.enclosing?.item;
        let evidence = Search::new(*self.context, self.signature, unifier).find(ty, display);
        Some(Use {
            item,
            arguments: [ty].into(),
            evidence: [evidence.ok()?].into(),
            node: NodeId::ROOT,
        })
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
