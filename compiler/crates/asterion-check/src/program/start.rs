//! The function that a program starts with.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{FunctionSignature, ItemKind, MAIN, Primitive, Signature, SignatureKind};
use asterion_span::{ItemId, NodeId, UnorderedMap};
use asterion_spec::SpecRule;

use crate::checked::{Checked, Failure, Use};
use crate::context::Context;
use crate::traits::contents;
use crate::traits::search;
use crate::traits::search::Search;
use crate::types::display::Writer;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::unify::Unifier;
use crate::types::written::{Source, Written};

/// The function that the program starts with. `None` if the program is a library.
#[must_use]
pub fn main_function(context: &Context<'_>) -> Option<ItemId> {
    let program = context.program();
    // The module and the function in it have the same name (PRG-01).
    let file = program.modules.find(MAIN)?;
    let item = (program.trees)(file).named(program.symbols.intern(MAIN))?;
    (item.kind == ItemKind::Function).then_some(item.id)
}

/// The effects of a function as its code was found to have them.
fn effects_of(checked: &Checked) -> &[TyId] {
    match checked.row.map(|row| checked.types.get(row)) {
        Some(Ty::Row(row)) => &row.effects,
        _ => &[],
    }
}

/// The system effects that `main` has, by its signature or by its code (PRG-03, PRG-78).
#[must_use]
pub fn system_effects_of_main(
    signature: &Signature,
    checked: Option<&Checked>,
    context: &Context<'_>,
) -> Vec<ItemId> {
    let SignatureKind::Function(function) = &signature.kind else {
        return Vec::new();
    };
    let written = function.effects.effects.iter().map(|effect| effect.effect);
    let checked = checked.filter(|_| function.finds_effects);
    let found = checked.into_iter().flat_map(|checked| {
        let effects = effects_of(checked).iter();
        effects.filter_map(|effect| {
            let Ty::Effect(item, _) = checked.types.get(*effect) else {
                return None;
            };
            Some(*item)
        })
    });
    let all = written.chain(found);
    all.filter(|effect| context.is_system_effect(*effect))
        .collect()
}

/// The failures that can leave `main`.
#[derive(Debug, Default)]
pub struct Failures {
    /// The types in them.
    pub types: Types,
    /// All of them, in the order of the code.
    pub all: Vec<Failure>,
}

/// Checks that the program can start with `main`, which nobody calls (PRG-02, PRG-03). `checked` is
/// what is known about its code, which says what it does if its signature does not (PRG-78).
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
        let report = Report::new(SpecRule::PRG_02, place, message);
        let note = "for the arguments of the program, write `Env.arguments()`, with `import \
                    std/system/env (Env)`";
        diagnostics.error(report.note(note));
    }
    let start = Start {
        context,
        main,
        signature,
        function,
        checked: checked.filter(|_| function.finds_effects),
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

/// The use of `item`, the function of a trait that writes a value as text, for a value of the type,
/// if the type implements the trait.
pub(crate) fn text_of(
    context: &Context<'_>,
    search: &mut Search<'_, '_>,
    ty: TyId,
    item: ItemId,
) -> Option<Use> {
    let of = (context.signatures)(item)?.enclosing?.item;
    let evidence = search.find(ty, of).ok()?;
    Some(Use {
        item,
        arguments: [ty].into(),
        evidence: [evidence].into(),
        node: NodeId::ROOT,
    })
}

/// The signature of `main`.
struct Start<'program, 'context> {
    context: &'context Context<'program>,
    main: ItemId,
    signature: &'context Signature,
    function: &'context FunctionSignature,
    /// Its code, if only that says what it does.
    checked: Option<&'context Checked>,
}

impl Start<'_, '_> {
    /// Checks the result and the effects.
    fn check_types(&self, diagnostics: &mut Diagnostics) -> Failures {
        let types = self.checked.map(|checked| checked.types.clone());
        let mut unifier = Unifier::with(types.unwrap_or_default());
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
        let mut all = self.failures_of_code(&mut unifier);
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

    /// The failures that the code of a `main` without `does` has. Those that cannot end the program
    /// were reported where they are.
    fn failures_of_code(&self, unifier: &mut Unifier) -> Vec<Failure> {
        let Some(checked) = self.checked else {
            return Vec::new();
        };
        let mut hidden = Diagnostics::default();
        let place = self.context.name_of(self.main);
        let effects = effects_of(checked);
        let failures = effects
            .iter()
            .filter_map(|effect| self.leaves(unifier, *effect, place, &mut hidden));
        failures.collect()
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
            let mut message =
                format!("`main` cannot have the effect `{name}`, because nothing handles it");
            let (rule, help) = if self.context.is_of_tests(item) {
                "`main` cannot have the effect `Test`, which only a test has"
                    .clone_into(&mut message);
                let help = "take it out of the type, and move what needs it into a `test`";
                (SpecRule::MOD_30, help)
            } else {
                let help = "write a `handle` for it in `main`; only effects of the standard \
                            library, such as `Files` from `std/system/files`, need none";
                (SpecRule::PRG_03, help)
            };
            let report = Report::new(rule, place, message);
            diagnostics.error(report.note(help));
            return None;
        }
        let error = arguments.first().copied()?;
        let mut search = Search::new(*self.context, self.signature, unifier);
        let display = self.context.function_in_prelude("Display", "display");
        let text = display.and_then(|item| text_of(self.context, &mut search, error, item));
        if let Some(text) = text {
            return Some(Failure { effect, text });
        }
        let name = self.text(&unifier.types, error);
        let message = format!(
            "a failure of type `{name}` cannot end the program, because `{name}` does not implement \
             `Display`"
        );
        let report = Report::new(SpecRule::PRG_03, place, message);
        diagnostics.error(
            report.note("look at the `Result` of the call in `main`, instead of a `?` after it"),
        );
        None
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
