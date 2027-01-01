//! Turns the checked declarations into Core.

use asterion_check::{ClauseTypes, Context, Need};
use asterion_core::{
    Body, Foreign, FoundBy, Function, InPlace, Point, Program, Reach, Start, Test,
};
use asterion_diag::{Diagnostics, Location, ice};
use asterion_resolve as resolve;
use asterion_resolve::{Generic, ItemKind, PackageId, Signature, SignatureKind};
use asterion_span::{Anchor, FileId, ItemId, NodeId, UnorderedMap};

use crate::code::lowering;
use crate::code::lowering::{Code, Lowered, Places};
use crate::code::scans::known;
use crate::code::types::Translation;
use crate::code::{traits, types};
use crate::compilation::Wanted;
use crate::project::checking::{FindChecked, Known};
use crate::project::declared;
use crate::project::library::reuse::Reuse;
use crate::project::program::Whole;
use crate::project::{Prepared, Project, Resolved};
use crate::start;
use crate::warnings::{copies, tasks};

/// The steps that look at all of the Core of a program. For a debugger, a changed value that got a name for a
/// moment keeps it, because a person looks for that name.
pub(crate) fn with_steps_for_all(program: Program, wanted: Wanted) -> InPlace {
    let joined = |program: Program| {
        if wanted == Wanted::Debugger {
            program
        } else {
            program.with_names_joined()
        }
    };
    let rounds = program
        .with_functions_for_types()
        .with_states_in_place()
        .with_rounds();
    let program = joined(joined(rounds).with_parts())
        .with_loops_over_leaves()
        .with_keys_found_by(FoundBy::Hash);
    let program = if wanted == Wanted::Program {
        program.with_constant_functions()
    } else {
        program
    };
    program.with_ordered_values().arrays_changed_in_place()
}

impl Project<'_> {
    /// Turns the program into Core, with what it reaches of the standard library, and runs the steps
    /// that look at all of it.
    pub(super) fn lower_all(
        &self,
        whole: &Whole<'_>,
        main: Option<Start>,
        context: &Context<'_>,
        found: &mut Vec<Diagnostics>,
    ) -> Program {
        let mut own = Program::default();
        let mut lowered = self.lower(whole.known, whole.own, whole.checked, &mut own);
        found.append(&mut lowered.found);
        own.main = main;
        let is_test_file = |file| whole.known.program.modules.is_test_file(file);
        let async_effect = context.async_effect();
        let needed = self.needed_for_problems(&own, async_effect, &is_test_file);
        if needed.as_ref().is_some_and(Vec::is_empty) {
            return own;
        }
        let program = match whole.reuse {
            Reuse::Checked => {
                let library = whole.library;
                let reach = match needed {
                    Some(starts) => own.reach_of_some(&starts, library),
                    None => own.reach_of(library),
                };
                behind_library(own, library, &reach, context, found)
            }
            Reuse::Again => self.behind_checked_library(whole, own, context, found),
        };
        found.push(tasks::errors(&program, &lowered, async_effect));
        // The steps below take longer than all others together if they look at the whole library.
        let changed = with_steps_for_all(program, self.wanted);
        found.push(copies::warnings(
            self,
            &changed,
            &lowered.places,
            whole.known.program.modules,
        ));
        changed.program
    }

    /// The functions about which the steps on Core can say something, if nobody runs the program: those
    /// that can change an array again and again. Nobody then needs what the others call. `None` if
    /// somebody needs all of it.
    fn needed_for_problems(
        &self,
        own: &Program,
        async_effect: Option<ItemId>,
        is_test_file: &dyn Fn(FileId) -> bool,
    ) -> Option<Vec<ItemId>> {
        // What a task of the program uses can be known only with the functions that it calls.
        let tests = own.tests.iter().map(|test| &test.body);
        let mut bodies = own.functions.iter().map(|one| &one.body).chain(tests);
        let mut functions = own.functions.iter();
        let has_tasks_to_follow = bodies.any(Body::has_later_handler)
            || functions.any(|one| one.body.passes_shared_variables(async_effect));
        if !self.wanted.is_only_read() || has_tasks_to_follow {
            return None;
        }
        let functions = own.functions.iter();
        let functions = functions.filter(|function| {
            function.body.can_repeat_changes() || function.body.calls_itself_with_more(function.id)
        });
        let items = functions.map(|function| function.id);
        let items = items.filter(|item| {
            self.file(item.file).package == PackageId::PROGRAM && !is_test_file(item.file)
        });
        Some(items.collect())
    }

    /// The program after what it reaches of the standard library, which was checked again with it.
    fn behind_checked_library(
        &self,
        whole: &Whole<'_>,
        own: Program,
        context: &Context<'_>,
        found: &mut Vec<Diagnostics>,
    ) -> Program {
        let count = whole.declarations.len().saturating_sub(whole.own.len());
        let declarations = whole.declarations.get(..count).unwrap_or_default();
        let mut library = Program::default();
        let lowered = self.lower(whole.known, declarations, whole.checked, &mut library);
        found.extend(lowered.found);
        let implementations = library.implementations.iter().chain(&own.implementations);
        let known = known::find(implementations, context);
        Program {
            known,
            ..own.after(&library)
        }
    }

    /// Turns declarations into Core, and adds them to `program`. Returns the problems with them.
    pub(crate) fn lower<'program>(
        &self,
        known: Known<'program>,
        declarations: &[Resolved<'program>],
        checked: &FindChecked<'program>,
        program: &mut Program,
    ) -> LoweredAll {
        let mut found = Vec::new();
        let mut places = UnorderedMap::default();
        let mut tests = Vec::new();
        for declaration in declarations {
            let (id, signature) = (declaration.item, declaration.signature);
            let context = known.context(declaration);
            self.describe(declaration, &context, program, &mut found);
            program.foreign.extend(self.foreign(declaration, &context));
            let (Some(body), Some(checked)) = (declaration.body, checked(id)) else {
                continue;
            };
            let needs = asterion_check::needs(id, signature, &context);
            let clauses = asterion_check::needs_of_clauses(&checked.clause_types, &context);
            let all_needs: Vec<Need> = needs.iter().copied().chain(clauses).collect();
            let generics = self.with_clause_types(signature, &checked.clause_types);
            let code = Code {
                item: id,
                project: self,
                generics: &generics,
                context: &context,
                needs: &all_needs,
                body,
                checked,
                first_point: self.is_covered(declaration).then_some(program.points.len()),
            };
            let Some(lowered) = lowering::lower(code, &mut found) else {
                continue;
            };
            let Lowered {
                body,
                places: own,
                points,
            } = lowered;
            program.points.extend(points.into_iter().map(|node| Point {
                file: id.file,
                line: (self.file(id.file).line_number(Anchor { item: id, node })).unwrap_or(1),
            }));
            places.insert(id, own);
            if signature.kind == SignatureKind::Test {
                match self.test(declaration, body, code) {
                    Ok(test) => {
                        tests.extend(test.is_some().then_some(id));
                        program.tests.extend(test);
                    }
                    Err(problem) => found.push(problem),
                }
                continue;
            }
            let fixed = self.fixed(declaration, &needs, &context);
            self.add_code(declaration, (&needs, fixed), body, program);
        }
        LoweredAll {
            found,
            places,
            tests,
        }
    }

    /// Adds what a declaration says without its code to `program`: a trait, an implementation, or types.
    pub(super) fn describe(
        &self,
        declaration: &Resolved<'_>,
        context: &Context<'_>,
        program: &mut Program,
        found: &mut Vec<Diagnostics>,
    ) {
        let (id, signature) = (declaration.item, declaration.signature);
        match &signature.kind {
            SignatureKind::Trait(declared) => match traits::declared(self, id, declared, context) {
                Ok(declared) => program.traits.push(declared),
                Err(problems) => found.extend(problems),
            },
            SignatureKind::Impl(_) => match traits::implementation(self, id, signature, context) {
                Ok(implementation) => {
                    program.declared.choices.extend(implementation.choice());
                    program.implementations.push(implementation);
                }
                Err(problems) => found.push(problems),
            },
            SignatureKind::Function(_)
            | SignatureKind::Type(..)
            | SignatureKind::Const(_)
            | SignatureKind::Test
            | SignatureKind::Effect(_)
            | SignatureKind::EffectName(_)
            | SignatureKind::TraitName(_)
            | SignatureKind::Unsupported => {}
        }
        let types = declared::add(self, declaration, context, &mut program.declared);
        found.extend(types.err());
    }

    /// Whether the code of a declaration notes when it is reached (CMD-03). That of tests and of
    /// other packages does not.
    fn is_covered(&self, declaration: &Resolved<'_>) -> bool {
        let file = self.file(declaration.item.file);
        self.wanted == Wanted::Coverage
            && file.package == PackageId::PROGRAM
            && !file.is_test()
            && declaration.signature.kind != SignatureKind::Test
    }

    /// The function of foreign code that this declares.
    fn foreign(&self, declaration: &Resolved<'_>, context: &Context<'_>) -> Option<Foreign> {
        let id = declaration.item;
        let SignatureKind::Function(function) = &declaration.signature.kind else {
            return None;
        };
        let kind = &self.item(id)?.kind;
        let ItemKind::ExternFunction(resolve::Foreign::JavaScript(Some(file))) = kind else {
            return None;
        };
        let file = file.strip_prefix("./").unwrap_or(file);
        let folder = Some(&self.file(id.file).folder).filter(|folder| !folder.is_empty());
        let text = |name| self.text(name);
        let shapes = asterion_check::shapes_of_foreign(id, declaration.signature, context);
        // Without them, the declaration has a mistake, and the program is not built.
        let shapes = shapes
            .unwrap_or_else(|| asterion_check::ForeignShapes::unchecked(function.parameters.len()));
        let all = |shapes: &[asterion_check::Shape]| {
            let shapes = shapes.iter().map(|shape| types::shape(shape, &text));
            shapes.collect::<Vec<_>>()
        };
        let (parameters, defined) = (all(&shapes.parameters), all(&shapes.defined));
        let result = types::shape(&shapes.result, &text);
        let package = self.file(id.file).package;
        let mut packages = self.packages.iter();
        Some(Foreign {
            id,
            package: (packages.position(|link| link.package == package)).unwrap_or_default(),
            name: self.text(id.name),
            file: folder.map_or(file.to_owned(), |folder| format!("{folder}/{file}")),
            parameters,
            result,
            defined,
            waits: shapes.waits,
        })
    }

    /// A declaration's type parameters, and those of its clauses under new names: `T$2` (EFF-02).
    fn with_clause_types(&self, signature: &Signature, clauses: &[ClauseTypes]) -> Vec<Generic> {
        let mut generics = signature.generics.clone();
        for clause in clauses {
            for (position, generic) in (clause.first..).zip(&clause.generics) {
                let name = format!("{}${position}", self.text(generic.name));
                generics.push(Generic {
                    name: self.symbols.intern(&name),
                    ..generic.clone()
                });
            }
        }
        generics
    }

    /// The types that the bounds of a function fix, in Core (TYP-34).
    fn fixed(
        &self,
        declaration: &Resolved<'_>,
        needs: &[Need],
        context: &Context<'_>,
    ) -> Vec<asterion_core::Fixed> {
        let (id, signature) = (declaration.item, declaration.signature);
        let fixings = asterion_check::fixings(id, signature, context);
        let translation = Translation {
            project: self,
            context,
            generics: &signature.generics,
            needs,
            types: &fixings.types,
        };
        let found = fixings.all.iter().filter_map(|fixing| {
            let of = asterion_check::Associated {
                of: fixing.of,
                by: fixing.by,
                name: fixing.name,
            };
            Some(asterion_core::Fixed {
                of: translation.associated(of)?,
                ty: translation.ty(fixing.ty)?,
            })
        });
        found.collect()
    }

    /// A test, unless it is one of a dependency: those are not tests of the program (PKG-06).
    fn test(
        &self,
        declaration: &Resolved<'_>,
        body: Body,
        code: Code<'_, '_>,
    ) -> Result<Option<Test>, Diagnostics> {
        let id = declaration.item;
        if self.file(id.file).package != PackageId::PROGRAM {
            return Ok(None);
        }
        let translation = Translation {
            project: self,
            context: code.context,
            generics: code.generics,
            needs: code.needs,
            types: &code.checked.types,
        };
        let failures = start::failures_in_core(&translation, &code.checked.failures);
        let Some(failures) = failures else {
            let mut problems = Diagnostics::default();
            let place = Location::node(id, NodeId::ROOT);
            let _error = ice!(problems, place, "a failure of a test is not in Core");
            return Err(problems);
        };
        Ok(Some(Test {
            module: declaration.module.to_owned(),
            name: test_name(&self.text(id.name)).to_owned(),
            body,
            failures,
        }))
    }

    /// Adds a function, or the function that calculates a value outside of functions.
    fn add_code(
        &self,
        declaration: &Resolved<'_>,
        given: (&[Need], Vec<asterion_core::Fixed>),
        body: Body,
        program: &mut Program,
    ) {
        let (needs, fixed) = given;
        let (id, signature) = (declaration.item, declaration.signature);
        let name = self.text(id.name);
        if let SignatureKind::Const(_) = signature.kind {
            program.values.push(id);
        }
        let generics = signature.generics.iter();
        program.functions.push(Function {
            id,
            name,
            type_parameters: generics.map(|generic| self.text(generic.name)).collect(),
            outer: signature.enclosing.map_or(0, |around| around.generics),
            needs: traits::needs(needs),
            fixed,
            body,
        });
    }
}

/// The program after what it reaches of the standard library.
fn behind_library(
    own: Program,
    library: &Prepared,
    reach: &Reach,
    context: &Context<'_>,
    found: &mut Vec<Diagnostics>,
) -> Program {
    let traits = ["Ord", "Iter"].map(|name| context.item_in_prelude(name));
    let traits = traits.into_iter().flatten();
    let of_library = traits.flat_map(|of| library.implementations_of(of));
    let of_library: Vec<_> = of_library.collect();
    let implementations = of_library.into_iter().chain(&own.implementations);
    let known = known::find(implementations, context);
    let core = library.core_for(reach);
    found.extend(core.found);
    Program {
        known,
        ..core.program.with(own)
    }
}

/// What turning declarations into Core gave besides the Core.
pub(crate) struct LoweredAll {
    pub(crate) found: Vec<Diagnostics>,
    /// For each function and test, where its loops, assignments, and reads are in the code.
    pub(crate) places: UnorderedMap<ItemId, Places>,
    /// The declarations of the tests that were added, in their order.
    pub(crate) tests: Vec<ItemId>,
}

/// The text between the quotes of `test "name"`, which identifies a test.
fn test_name(identity: &str) -> &str {
    let quoted = identity.strip_prefix("test ").unwrap_or(identity);
    let inside = quoted
        .strip_prefix('"')
        .and_then(|name| name.strip_suffix('"'));
    inside.unwrap_or(quoted)
}
