//! What a name can stand for, and how it is found (MOD-24).

use std::ops::RangeInclusive;

use asterion_diag::{Edge, Edit, ErrorReported, Fix, Location, Report};
use asterion_span::{FileId, ItemId, NodeId, Symbol, SymbolTable};
use asterion_spec::SpecRule;
use asterion_spec::library::Known;

use crate::modules::item_tree::{Item, ItemTree, Visibility};
use crate::modules::module_scope::ModuleScope;
use crate::modules::packages::Modules;
use crate::types::TraitNames;

/// Whether a name occurs in a file.
pub type Mentions<'program> = dyn Fn(FileId, &str) -> bool + 'program;

/// What every step needs to know about the whole program.
#[derive(Clone, Copy)]
pub struct Program<'program> {
    /// All names.
    pub symbols: &'program SymbolTable,
    /// All modules.
    pub modules: &'program Modules,
    /// The declarations of a file.
    pub trees: &'program dyn Fn(FileId) -> &'program ItemTree,
    /// Whether a name occurs in a file. This is asked before its declarations, because those of a
    /// module that the program does not reach are only read when a message needs them.
    pub mentions: &'program Mentions<'program>,
    /// What the names for several traits stand for (TYP-101).
    pub trait_names: &'program TraitNames,
}

impl<'program> Program<'program> {
    /// Looks up a declaration.
    #[must_use]
    pub fn item(&self, id: ItemId) -> Option<&'program Item> {
        (self.trees)(id.file).item(id)
    }

    /// Whether a declaration of the standard library is not for the file `from`. Nobody outside of
    /// the library has to know that it is there.
    #[must_use]
    pub fn is_internal(&self, item: &Item, from: FileId) -> bool {
        !item.visible_to(from, self.modules) && self.modules.is_in_library(item.id.file)
    }

    /// Whether `item` is this declaration of the standard library.
    #[must_use]
    pub fn is(&self, item: ItemId, known: Known) -> bool {
        self.modules.is(item, known, self.symbols)
    }

    pub(crate) fn text(&self, symbol: Symbol) -> String {
        self.symbols.text(symbol)
    }
}

/// The names that the code of one module can use.
#[derive(Clone, Copy)]
pub struct Names<'program> {
    /// The whole program.
    pub program: Program<'program>,
    /// The names of the module itself.
    pub own: &'program ModuleScope,
    /// The names that every module can use. The prelude itself has none.
    pub prelude: Option<&'program ModuleScope>,
}

/// What a name in a module refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Definition {
    /// An imported module.
    Module(FileId),
    /// A function.
    Function(ItemId),
    /// A top-level `let`.
    Const(ItemId),
    /// A type.
    Type(ItemId),
    /// A trait or a name for several.
    Trait(ItemId),
    /// An effect or an alias for several.
    Effect(ItemId),
    /// A type that is built into the language.
    Primitive(Primitive),
    /// `Array`, which is built into the language as well, but has a type parameter.
    Array,
    /// Something that could not be found, which was reported where it was imported.
    Error(ErrorReported),
}

/// What creates a value of a type, and what a pattern can look for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constructor {
    /// The name of a record, of an `opaque` type that wraps another, or of an alias.
    Type(ItemId),
    /// A variant of a sum type.
    Variant {
        /// The sum type.
        of: ItemId,
        /// The name of the variant.
        name: Symbol,
    },
    /// `Self` in an implementation, or the variant with this name, as in `Self.Open`.
    Own(Option<Symbol>),
    /// A variant that is written by name alone. If the expected type has such a variant, that is
    /// the one (TYP-40).
    Unqualified {
        /// The name of the variant.
        name: Symbol,
        /// Its type if the expected type is not known.
        fallback: Option<ItemId>,
    },
}

/// The types that are built into the language (TYP-01 to TYP-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Primitive {
    /// `i8`
    I8,
    /// `i16`
    I16,
    /// `i32`
    I32,
    /// `i64`
    I64,
    /// `u8`
    U8,
    /// `u16`
    U16,
    /// `u32`
    U32,
    /// `u64`
    U64,
    /// `usize`
    Usize,
    /// `f32`
    F32,
    /// `f64`
    F64,
    /// `Bool`
    Bool,
    /// `Char`
    Char,
    /// `String`
    String,
    /// `Unit`
    Unit,
    /// `Never`
    Never,
}

impl Primitive {
    /// All of them.
    pub const ALL: [Self; 16] = [
        Self::I8,
        Self::I16,
        Self::I32,
        Self::I64,
        Self::U8,
        Self::U16,
        Self::U32,
        Self::U64,
        Self::Usize,
        Self::F32,
        Self::F64,
        Self::Bool,
        Self::Char,
        Self::String,
        Self::Unit,
        Self::Never,
    ];

    /// Its name in code.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::Usize => "usize",
            Self::F32 => "f32",
            Self::F64 => "f64",
            Self::Bool => "Bool",
            Self::Char => "Char",
            Self::String => "String",
            Self::Unit => "Unit",
            Self::Never => "Never",
        }
    }

    /// Whether it is `f32` or `f64`.
    #[must_use]
    pub fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }

    /// The values from the smallest to the largest, if it is a type for whole numbers (TYP-01, TYP-45).
    #[must_use]
    pub fn integer_range(self) -> Option<RangeInclusive<i128>> {
        const LARGEST_SIZE: i128 = (1 << 53) - 1;
        Some(match self {
            Self::I8 => i8::MIN.into()..=i8::MAX.into(),
            Self::I16 => i16::MIN.into()..=i16::MAX.into(),
            Self::I32 => i32::MIN.into()..=i32::MAX.into(),
            Self::I64 => i64::MIN.into()..=i64::MAX.into(),
            Self::U8 => 0..=u8::MAX.into(),
            Self::U16 => 0..=u16::MAX.into(),
            Self::U32 => 0..=u32::MAX.into(),
            Self::U64 => 0..=u64::MAX.into(),
            Self::Usize => 0..=LARGEST_SIZE,
            Self::F32
            | Self::F64
            | Self::Bool
            | Self::Char
            | Self::String
            | Self::Unit
            | Self::Never => return None,
        })
    }

    /// Why `value` is no number of this type for whole numbers, for the end of a message: "too large for `u8`,
    /// which ends at 255". Every message about such a number says it with this.
    #[must_use]
    pub fn outside(self, value: i128) -> Option<String> {
        let range = self.integer_range()?;
        let (name, smallest, largest) = (self.name(), range.start(), range.end());
        if value < *smallest {
            Some(format!(
                "too small for `{name}`, which starts at {smallest}"
            ))
        } else if value > *largest {
            Some(format!("too large for `{name}`, which ends at {largest}"))
        } else {
            None
        }
    }

    /// Whether it is a type for numbers.
    #[must_use]
    pub fn is_number(self) -> bool {
        self.is_float() || self.integer_range().is_some()
    }

    /// The type with this name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|primitive| primitive.name() == name)
    }
}

/// A type that is built into the language, as the library declares it (TYP-105).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltIn {
    /// One without type parameters.
    Primitive(Primitive),
    /// `Array[T]`
    Array,
}

impl BuiltIn {
    /// The type with this name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        if name == "Array" {
            return Some(Self::Array);
        }
        Primitive::named(name).map(Self::Primitive)
    }

    /// Its name in code.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Primitive(primitive) => primitive.name(),
            Self::Array => "Array",
        }
    }

    pub(crate) fn definition(self) -> Definition {
        match self {
            Self::Primitive(primitive) => Definition::Primitive(primitive),
            Self::Array => Definition::Array,
        }
    }
}

impl Definition {
    /// The declaration, if it is one that a module has.
    pub(crate) fn item(self) -> Option<ItemId> {
        match self {
            Self::Function(item)
            | Self::Const(item)
            | Self::Type(item)
            | Self::Trait(item)
            | Self::Effect(item) => Some(item),
            Self::Module(_) | Self::Primitive(_) | Self::Array | Self::Error(_) => None,
        }
    }
}

impl Names<'_> {
    /// What `name` stands for, apart from local variables and type parameters.
    #[must_use]
    pub fn find(&self, name: Symbol) -> Option<Definition> {
        let in_prelude = || {
            let found = self.prelude?.find(name)?;
            let item = self.program.item(found.item()?)?;
            (item.visibility != Visibility::Private).then_some(found)
        };
        let built_in = || BuiltIn::named(&self.program.text(name)).map(BuiltIn::definition);
        (self.own.find(name)).or_else(in_prelude).or_else(built_in)
    }

    /// Whether the module `from` can write the name of the trait `of` (EXP-39): it declares or
    /// imports it or a name for several traits that stands for it, it is in the prelude, also if
    /// something else hides its name, or an imported module makes a qualified name possible.
    #[must_use]
    pub fn can_name_trait(&self, of: ItemId, from: FileId) -> bool {
        let Some(item) = self.program.item(of) else {
            return false;
        };
        let is_it = |found| found == Some(Definition::Trait(of));
        // One of the prelude is there also if the module has something else with its name.
        let in_prelude =
            || item.visibility != Visibility::Private && is_it(self.find_in_prelude(item.id.name));
        if is_it(self.find(item.id.name)) || in_prelude() {
            return true;
        }
        // A name for several traits names each of them (TYP-101).
        let mut several = self.program.trait_names.with_part(of);
        if several.any(|name| self.can_name_trait(name, from)) {
            return true;
        }
        let modules = self.program.modules;
        if !item.visible_to(from, modules) {
            return false;
        }
        let mut names = self.own.names().iter();
        names.any(|name| {
            let Some(Definition::Module(file)) = self.own.find(*name) else {
                return false;
            };
            let given = self.program.given(file, item.id.name);
            given.is_some_and(|given| given.item.id == of && given.is_for(from, modules))
        })
    }

    /// What `name` stands for in the prelude, even if the module hides it.
    #[must_use]
    pub fn find_in_prelude(&self, name: Symbol) -> Option<Definition> {
        let prelude = Names {
            own: self.prelude.unwrap_or(self.own),
            prelude: None,
            ..*self
        };
        prelude.find(name)
    }

    /// The type of the variant `name` where the expected type is not known (TYP-40, MOD-19).
    pub(crate) fn owner_of_variant(&self, name: Symbol) -> Option<ItemId> {
        if let [first, others @ ..] = self.own.owners(name) {
            return others.is_empty().then_some(*first);
        }
        let mut owners = self.prelude?.owners(name).iter().copied();
        owners.find(|owner| {
            let owner = self.program.text(owner.name);
            owner == "Option" || owner == "Result"
        })
    }
}

/// The report about using a declaration that belongs to another module alone.
pub(crate) fn private(item: &Item, name: &str, place: Location) -> Report {
    let declared = Location::node(item.id, item.name);
    Report::new(
        SpecRule::MOD_10,
        place,
        format!("`{name}` is private to its module"),
    )
    .label(declared, "declared here without `pub`")
    .note("to use it in other modules of this package, write `pub(pkg)` before it")
    .fix(Fix::new(
        format!("write `pub(pkg)` before `{name}` where it is declared"),
        Edit::Insert {
            location: Location::node(item.id, NodeId::ROOT),
            side: Edge::Before,
            text: "pub(pkg) ".to_owned(),
        },
    ))
}

/// The report about using a declaration that belongs to another package alone (PKG-06).
pub(crate) fn other_package(item: &Item, name: &str, place: Location) -> Report {
    let declared = Location::node(item.id, item.name);
    Report::new(
        SpecRule::PKG_06,
        place,
        format!("`{name}` can be used only in the package that declares it"),
    )
    .label(declared, "declared here with `pub(pkg)`")
    .note("to use it in other packages, write `pub` before it")
}
