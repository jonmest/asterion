//! What the checker can ask about the rest of the program.

use asterion_diag::Location;
use asterion_resolve::{
    BinaryOperator, Definition, Generic, Implementation, ItemKind, Names, Operation, Program,
    Signature, SignatureKind, Trait, TypeDefinition, TypeShape,
};
use asterion_span::{ItemId, NodeId, Symbol};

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

/// The effects that the system handles, and the modules that declare them (PRG-06).
const SYSTEM_EFFECTS: &[SystemEffect] = &[
    FILES,
    FILE_SYSTEM,
    PROCESSES,
    NET,
    HTTP,
    HTTP_SERVER,
    HTTP_SETUP,
    HTTPS_CLIENT,
    HTTP_PARTS,
    POSTGRES,
    GRPC,
    SQLITE,
    KAFKA,
    SystemEffect {
        module: "std/random",
        name: "Random",
    },
    SystemEffect {
        module: "std/clock",
        name: "Clock",
    },
    CONSOLE,
    STANDARD_ERROR,
    SystemEffect {
        module: "std/inspect",
        name: "Inspect",
    },
    SystemEffect {
        module: "std/env",
        name: "Env",
    },
    ASYNC,
    IO,
];

/// Files and folders (PRG-13).
const FILES: SystemEffect = SystemEffect {
    module: "std/files",
    name: "Files",
};

/// Links, permissions, and temporary folders (PRG-53).
const FILE_SYSTEM: SystemEffect = SystemEffect {
    module: "std/files",
    name: "FileSystem",
};

/// Other programs (PRG-60).
const PROCESSES: SystemEffect = SystemEffect {
    module: "std/process",
    name: "Processes",
};

/// Standard input and output (PRG-11).
const CONSOLE: SystemEffect = SystemEffect {
    module: "std/console",
    name: "Console",
};

/// The output for errors and logs (PRG-33).
const STANDARD_ERROR: SystemEffect = SystemEffect {
    module: "std/console",
    name: "StandardError",
};

/// Waiting without using the processor (EFF-20).
const ASYNC: SystemEffect = SystemEffect {
    module: "std/async",
    name: "Async",
};

/// Network connections (PRG-17).
const NET: SystemEffect = SystemEffect {
    module: "std/net",
    name: "Net",
};

/// Requests to web servers (PRG-16).
const HTTP: SystemEffect = SystemEffect {
    module: "std/http",
    name: "Http",
};

/// Web servers that answer requests (PRG-18).
const HTTP_SERVER: SystemEffect = SystemEffect {
    module: "std/http",
    name: "HttpServer",
};

/// Requests that present a certificate (PRG-16).
const HTTPS_CLIENT: SystemEffect = SystemEffect {
    module: "std/http",
    name: "HttpsClient",
};

/// Web servers with settings (PRG-18).
const HTTP_SETUP: SystemEffect = SystemEffect {
    module: "std/http",
    name: "HttpSetup",
};

/// The client of Postgres (PRG-28).
const POSTGRES: SystemEffect = SystemEffect {
    module: "std/postgres",
    name: "Postgres",
};

/// Servers and calls of gRPC (PRG-75).
const GRPC: SystemEffect = SystemEffect {
    module: "std/grpc",
    name: "Grpc",
};

/// `SQLite` in the process of the program (PRG-70).
const SQLITE: SystemEffect = SystemEffect {
    module: "std/sqlite",
    name: "Sqlite",
};

/// The client of Kafka (PRG-31).
const KAFKA: SystemEffect = SystemEffect {
    module: "std/kafka",
    name: "Kafka",
};

/// Bodies in parts, for web servers and requests (PRG-19).
const HTTP_PARTS: SystemEffect = SystemEffect {
    module: "std/http",
    name: "HttpParts",
};

/// Marks calls to foreign code (PRG-08).
const IO: SystemEffect = SystemEffect {
    module: "std/foreign",
    name: "IO",
};

struct SystemEffect {
    module: &'static str,
    name: &'static str,
}

/// What handles an effect of the system in a test: the module of the library that declares both, the
/// effect, and what to write (MOD-23).
const FOR_TESTS: &[(&str, &str, &str)] = &[
    ("std/files", "Files", FILES_IN_MEMORY),
    ("std/files", "FileSystem", FILES_IN_MEMORY),
    ("std/console", "Console", COLLECTED),
    ("std/console", "StandardError", COLLECTED),
    (
        "std/random",
        "Random",
        "write `with random.seeded(7)` before it, which gives the same values every time",
    ),
    (
        "std/async",
        "Async",
        "write `with async.simulate` before it, in which waiting takes no time",
    ),
    (
        "std/process",
        "Processes",
        "`process.answered` handles it with a function that plays the other program",
    ),
    (
        "std/http",
        "Http",
        "`http.answered` handles it with a function that plays the server",
    ),
];

const FILES_IN_MEMORY: &str =
    "write `with files.in_memory([])` before it, which has files without a disk";

const COLLECTED: &str = "`console.collected { ... }` around it gives what was written";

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

    /// Whether the name of a trait means something else in this module.
    pub(crate) fn is_hidden(&self, of: ItemId) -> bool {
        let found = self.names.find(of.name);
        found.is_some_and(|found| found != Definition::Trait(of))
    }

    /// A function of a trait in the prelude.
    pub(crate) fn function_in_prelude(&self, of: &str, name: &str) -> Option<ItemId> {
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

    /// A trait of the prelude.
    pub(crate) fn prelude_trait(&self, name: &str) -> Option<ItemId> {
        let Definition::Trait(item) = self.in_prelude(name)? else {
            return None;
        };
        Some(item)
    }

    /// The function that an operator for ranges calls. Only the prelude can use its name.
    pub(crate) fn range(&self, operator: BinaryOperator) -> Option<ItemId> {
        let name = if operator == BinaryOperator::RangeInclusive {
            "range_with_end"
        } else {
            "range"
        };
        if let Definition::Function(item) = self.in_prelude(name)? {
            return Some(item);
        }
        None
    }

    /// The effect of functions that can fail (EFF-17).
    pub(crate) fn fail(&self) -> Option<ItemId> {
        if let Definition::Effect(item) = self.in_prelude("Fail")? {
            return Some(item);
        }
        None
    }

    /// Whether the system handles an effect, so that `main` can have it (PRG-06).
    #[must_use]
    pub fn is_system_effect(&self, item: ItemId) -> bool {
        SYSTEM_EFFECTS.iter().any(|effect| self.is(item, effect))
    }

    /// Whether this is `IO`, which marks calls to foreign code (PRG-08).
    pub(crate) fn is_io(&self, item: ItemId) -> bool {
        self.is(item, &IO)
    }

    /// The standard effect `Async` from `std/async`, if loaded (EFF-20).
    #[must_use]
    pub fn async_effect(&self) -> Option<ItemId> {
        self.effect_item(&ASYNC)
    }

    /// The standard effect `Console` from `std/console`, if loaded (PRG-11).
    #[must_use]
    pub fn console_effect(&self) -> Option<ItemId> {
        self.effect_item(&CONSOLE)
    }

    /// The standard effect `Http` from `std/http`, if loaded (PRG-16).
    #[must_use]
    pub fn http_effect(&self) -> Option<ItemId> {
        self.effect_item(&HTTP)
    }

    /// What to write in a test for an effect that the library can handle there.
    pub(crate) fn for_tests(&self, item: ItemId) -> Option<&'static str> {
        let known = FOR_TESTS
            .iter()
            .find(|(module, name, _)| self.is(item, &SystemEffect { module, name }));
        known.map(|(_, _, advice)| *advice)
    }

    /// The declaration of a standard effect, if its module is loaded.
    fn effect_item(&self, effect: &SystemEffect) -> Option<ItemId> {
        let Program {
            symbols,
            modules,
            trees,
        } = self.program();
        let file = modules.find(effect.module)?;
        let item = trees(file).named(symbols.intern(effect.name))?;
        matches!(item.kind, ItemKind::Effect(_)).then_some(item.id)
    }

    /// Whether `item` is `spawn` or `start` from `std/async` (EFF-31).
    pub(crate) fn is_task_starter(&self, item: ItemId) -> bool {
        let Program {
            symbols, modules, ..
        } = self.program();
        modules.find(ASYNC.module) == Some(item.file)
            && (symbols.intern("spawn") == item.name || symbols.intern("start") == item.name)
    }

    fn is(&self, item: ItemId, effect: &SystemEffect) -> bool {
        let Program {
            symbols, modules, ..
        } = self.program();
        modules.find(effect.module) == Some(item.file) && symbols.intern(effect.name) == item.name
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

    /// A type declared in a module of the library, such as `Map` of `std/map`.
    pub(crate) fn module_type(&self, module: &str, name: &str) -> Option<ItemId> {
        let program = self.program();
        let file = program.modules.find(module)?;
        let name = program.symbols.intern(name);
        let found = (program.trees)(file).named(name)?;
        matches!(found.kind, ItemKind::Type(..)).then_some(found.id)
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

    /// The type of `try` (EFF-19).
    pub(crate) fn result(&self) -> Option<ItemId> {
        if let Definition::Type(item) = self.in_prelude("Result")? {
            return Some(item);
        }
        None
    }

    /// `Option`, which is `null` or a value in foreign code (FFI-23).
    pub(crate) fn option(&self) -> Option<ItemId> {
        if let Definition::Type(item) = self.in_prelude("Option")? {
            return Some(item);
        }
        None
    }

    /// The type of `[a, ..rest]` (EXP-49).
    pub(crate) fn list(&self) -> Option<List> {
        let Definition::Type(item) = self.in_prelude("List")? else {
            return None;
        };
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

    pub(crate) fn is_sum(&self, item: ItemId) -> bool {
        let found = self.names.program.item(item).map(|item| &item.kind);
        matches!(found, Some(ItemKind::Type(TypeShape::Sum(_), _)))
    }
}
