//! What the checker can ask about the rest of the program.

use asterion_diag::Location;
use asterion_resolve::{
    BinaryOperator, Definition, Generic, Implementation, ItemKind, Names, Operation, Program,
    Signature, SignatureKind, Trait, TypeDefinition, TypeShape,
};
use asterion_span::{FileId, ItemId, NodeId, Symbol};
use asterion_spec::library::{Known, names};

use crate::program::system_effects::{FOR_TESTS, ForTests, SYSTEM_EFFECTS};
use crate::traits::implementations::Implementations;

/// The rest of the program, as seen by the declaration that is checked.
#[derive(Clone, Copy)]
pub struct Context<'program> {
    /// The names that its module can use.
    pub names: Names<'program>,
    /// The signatures of all declarations. `None` if there is no such declaration.
    pub signatures: &'program dyn Fn(ItemId) -> Option<&'program Signature>,
    /// The implementations of all traits.
    pub implementations: &'program Implementations,
}

/// The type `List`, which the prelude declares.
#[derive(Clone, Copy)]
pub(crate) struct List {
    pub(crate) item: ItemId,
    /// The variant without elements.
    pub(crate) empty: Symbol,
    /// The variant with an element and the rest of the list.
    pub(crate) link: Symbol,
}

/// The declaration of an effect.
#[derive(Clone, Copy)]
pub(crate) struct DeclaredEffect<'program> {
    pub(crate) operations: &'program [Operation],
    pub(crate) signature: &'program Signature,
}

/// The declaration of an implementation.
#[derive(Clone, Copy)]
pub(crate) struct Implemented<'program> {
    pub(crate) item: ItemId,
    pub(crate) signature: &'program Signature,
    pub(crate) implementation: &'program Implementation,
}

/// The declaration of a type.
#[derive(Clone, Copy)]
pub(crate) struct Declared<'program> {
    pub(crate) generics: &'program [Generic],
    pub(crate) definition: &'program TypeDefinition,
    pub(crate) signature: &'program Signature,
}

impl<'program> Context<'program> {
    pub(crate) fn program(&self) -> Program<'program> {
        self.names.program
    }

    pub(crate) fn text(&self, symbol: Symbol) -> String {
        self.names.program.symbols.text(symbol)
    }

    pub(crate) fn declared(&self, item: ItemId) -> Option<Declared<'program>> {
        let signature = (self.signatures)(item)?;
        if let SignatureKind::Type(definition, _) = &signature.kind {
            Some(Declared {
                generics: &signature.generics,
                definition,
                signature,
            })
        } else {
            None
        }
    }

    /// The declaration of an effect. `None` if the name stands for several effects (EFF-37).
    pub(crate) fn effect(&self, item: ItemId) -> Option<DeclaredEffect<'program>> {
        let signature = (self.signatures)(item)?;
        if let SignatureKind::Effect(operations) = &signature.kind {
            return Some(DeclaredEffect {
                operations,
                signature,
            });
        }
        None
    }

    /// A declaration of the prelude.
    fn in_prelude(&self, name: &str) -> Option<Definition> {
        self.names
            .find_in_prelude(self.program().symbols.intern(name))
    }

    /// The type, trait, or function of the prelude with this name, which may be private.
    #[must_use]
    pub fn item_in_prelude(&self, name: &str) -> Option<ItemId> {
        match self.in_prelude(name)? {
            Definition::Function(item)
            | Definition::Const(item)
            | Definition::Type(item)
            | Definition::Trait(item)
            | Definition::Effect(item) => Some(item),
            Definition::Module(_)
            | Definition::Primitive(_)
            | Definition::Array
            | Definition::Error(_) => None,
        }
    }

    /// A declaration of a module of the library, if the program was compiled with it.
    #[must_use]
    pub fn item_of(&self, known: Known) -> Option<ItemId> {
        let program = self.program();
        let file = program.modules.find(known.module)?;
        let name = program.symbols.find(known.name)?;
        Some(program.given(file, name)?.item.id)
    }

    /// Whether the name of a trait means something else in this module.
    pub(crate) fn is_hidden(&self, of: ItemId) -> bool {
        let found = self.names.find(of.name);
        found.is_some_and(|found| found != Definition::Trait(of))
    }

    /// Whether a function of a trait of the library is not for programs, as `_hash` of `Ord`: its name begins
    /// with `_`. The compiler writes and calls it, and code of the file `from` cannot name it.
    pub(crate) fn is_only_for_the_library(&self, of: ItemId, name: Symbol, from: FileId) -> bool {
        let modules = &self.program().modules;
        let is_marked = self.text(name).starts_with('_');
        is_marked && modules.is_in_library(of.file) && !modules.is_in_library(from)
    }

    /// A function of a trait in the prelude.
    #[must_use]
    pub fn function_in_prelude(&self, of: &str, name: &str) -> Option<ItemId> {
        let Definition::Trait(of) = self.in_prelude(of)? else {
            return None;
        };
        let name = self.program().symbols.intern(name);
        let mut members = self.declared_trait(of)?.members.iter();
        members
            .find(|member| member.name == name)
            .map(|member| member.item)
    }

    /// A function of the prelude, which may be private.
    pub(crate) fn prelude_function(&self, name: &str) -> Option<ItemId> {
        let Definition::Function(item) = self.in_prelude(name)? else {
            return None;
        };
        Some(item)
    }

    /// `attempt`, which gives one `Result` for several calls (EFF-49).
    #[must_use]
    pub fn attempt(&self) -> Option<ItemId> {
        self.prelude_function("attempt")
    }

    /// A trait of the prelude.
    pub(crate) fn prelude_trait(&self, name: &str) -> Option<ItemId> {
        let Definition::Trait(item) = self.in_prelude(name)? else {
            return None;
        };
        Some(item)
    }

    /// The function that an operator for ranges calls. Only its module can use its name.
    pub(crate) fn range(&self, operator: BinaryOperator) -> Option<ItemId> {
        self.item_of(if operator == BinaryOperator::RangeInclusive {
            names::RANGE_WITH_END
        } else {
            names::RANGE_WITHOUT_END
        })
    }

    /// The effect of functions that can fail (EFF-17).
    #[must_use]
    pub fn fail(&self) -> Option<ItemId> {
        if let Definition::Effect(item) = self.in_prelude("Fail")? {
            return Some(item);
        }
        None
    }

    /// Whether the system handles an effect, so that `main` can have it (PRG-06).
    #[must_use]
    pub fn is_system_effect(&self, item: ItemId) -> bool {
        SYSTEM_EFFECTS.iter().any(|effect| self.is(item, *effect))
    }

    /// Whether this is `IO`, which marks calls to foreign code (PRG-08).
    pub(crate) fn is_io(&self, item: ItemId) -> bool {
        self.is(item, names::IO)
    }

    /// Whether this is `Test`, which marks what only a test can do (MOD-30).
    pub(crate) fn is_of_tests(&self, item: ItemId) -> bool {
        self.is(item, names::TEST)
    }

    /// The standard effect `Async` from `std/async`, if loaded (EFF-20).
    #[must_use]
    pub fn async_effect(&self) -> Option<ItemId> {
        self.effect_item(names::ASYNC)
    }

    /// The standard effect `Console` from `std/core/output`, if loaded (PRG-11).
    #[must_use]
    pub fn console_effect(&self) -> Option<ItemId> {
        self.effect_item(names::CONSOLE)
    }

    /// The standard effect `Http` from `std/net/http`, if loaded (PRG-16).
    #[must_use]
    pub fn http_effect(&self) -> Option<ItemId> {
        self.effect_item(names::HTTP)
    }

    /// The standard effect `Browser` from `std/web/page/browser`, if loaded (PRG-200).
    #[must_use]
    pub fn browser_effect(&self) -> Option<ItemId> {
        self.effect_item(names::BROWSER)
    }

    /// What to write in a test for an effect that the library can handle there.
    pub(crate) fn for_tests(&self, item: ItemId) -> Option<String> {
        let known = FOR_TESTS.iter().find(|known| self.is(item, known.effect));
        known.map(ForTests::advice)
    }

    /// The declaration of a standard effect, if its module is loaded.
    fn effect_item(&self, effect: Known) -> Option<ItemId> {
        let program = self.program();
        let file = program.modules.find(effect.module)?;
        let given = program.given(file, program.symbols.intern(effect.name))?;
        let item = given.item;
        matches!(item.kind, ItemKind::Effect(_)).then_some(item.id)
    }

    /// Whether `item` is `spawn` from `std/async` (EFF-31).
    pub(crate) fn is_task_starter(&self, item: ItemId) -> bool {
        self.is(item, names::SPAWN)
    }

    /// Whether `item` is the type `Task` from `std/async` (EFF-21).
    pub(crate) fn is_task(&self, item: ItemId) -> bool {
        self.is(item, names::TASK)
    }

    /// Whether `item` is this declaration of the library.
    #[must_use]
    pub fn is(&self, item: ItemId, known: Known) -> bool {
        self.program().is(item, known)
    }

    /// Whether a type parameter stands only for effects that cannot fail (EFF-45).
    pub(crate) fn cannot_fail(&self, generic: &Generic) -> bool {
        let mut bounds = generic.bounds.iter().filter_map(|bound| bound.of.ok());
        bounds.any(|of| self.is_no_fail(of))
    }

    /// `NoFail`
    pub(crate) fn is_no_fail(&self, of: ItemId) -> bool {
        matches!(self.in_prelude("NoFail"), Some(Definition::Trait(item)) if item == of)
    }

    /// A type of the prelude, such as `Range`.
    pub(crate) fn prelude_type(&self, name: &str) -> Option<ItemId> {
        if let Definition::Type(item) = self.in_prelude(name)? {
            Some(item)
        } else {
            None
        }
    }

    /// A type declared in a module of the library, such as `Map` of `std/core/map`.
    pub(crate) fn module_type(&self, known: Known) -> Option<ItemId> {
        let program = self.program();
        let file = program.modules.find(known.module)?;
        let name = program.symbols.intern(known.name);
        let found = program.given(file, name)?.item;
        matches!(found.kind, ItemKind::Type(..)).then_some(found.id)
    }

    pub(crate) fn is_stream(&self, item: ItemId) -> bool {
        self.module_type(names::STREAM) == Some(item)
    }

    /// The declaration of a trait.
    pub(crate) fn declared_trait(&self, item: ItemId) -> Option<&'program Trait> {
        if let SignatureKind::Trait(declared) = &(self.signatures)(item)?.kind {
            return Some(declared);
        }
        None
    }

    /// The signature of a trait, whose first type parameter is `Self`.
    pub(crate) fn trait_signature(&self, item: ItemId) -> Option<&'program Signature> {
        let signature = (self.signatures)(item)?;
        matches!(signature.kind, SignatureKind::Trait(_)).then_some(signature)
    }

    pub(crate) fn implementation(&self, item: ItemId) -> Option<Implemented<'program>> {
        let signature = (self.signatures)(item)?;
        if let SignatureKind::Impl(implementation) = &signature.kind {
            return Some(Implemented {
                item,
                signature,
                implementation,
            });
        }
        None
    }

    /// The type of the call of a function that can fail (EFF-19).
    #[must_use]
    pub fn result(&self) -> Option<ItemId> {
        if let Definition::Type(item) = self.in_prelude("Result")? {
            return Some(item);
        }
        None
    }

    /// `Option`, which is `null` or a value in foreign code (FFI-23).
    #[must_use]
    pub fn option(&self) -> Option<ItemId> {
        if let Definition::Type(item) = self.in_prelude("Option")? {
            return Some(item);
        }
        None
    }

    /// The type of `[a, ..rest]` (EXP-49).
    pub(crate) fn list(&self) -> Option<List> {
        let item = self.module_type(names::LIST)?;
        let TypeDefinition::Sum(variants) = self.declared(item)?.definition else {
            return None;
        };
        let [empty, link] = &variants[..] else {
            return None;
        };
        Some(List {
            item,
            empty: empty.name,
            link: link.name,
        })
    }

    /// The name of a declaration, for a label.
    pub(crate) fn name_of(&self, item: ItemId) -> Location {
        let found = self.names.program.item(item);
        let node = found.map_or(NodeId::ROOT, |found| found.name);
        Location::node(item, node)
    }

    /// Whether code in the file of `from` can see what the type `item` consists of (MOD-14).
    pub(crate) fn is_open(&self, item: ItemId, from: ItemId) -> bool {
        let found = self.names.program.item(item);
        found.is_some_and(|item| item.is_open_to(from.file))
    }

    /// Whether patterns in the file of `from` can look into a type. A text with its tag looks into an opaque type
    /// everywhere (EXP-68).
    pub(crate) fn has_patterns(&self, item: ItemId, from: ItemId) -> bool {
        let declared = self.declared(item);
        let is_wrapper = declared
            .is_some_and(|declared| matches!(declared.definition, TypeDefinition::Wrapper(_)));
        is_wrapper || self.is_open(item, from)
    }

    pub(crate) fn is_sum(&self, item: ItemId) -> bool {
        let found = self.names.program.item(item).map(|item| &item.kind);
        matches!(found, Some(ItemKind::Type(TypeShape::Sum(_), _)))
    }
}
