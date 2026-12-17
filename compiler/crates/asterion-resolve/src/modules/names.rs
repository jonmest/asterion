//! What a name can stand for, and how it is found (MOD-24).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use asterion_diag::ErrorReported;
use asterion_span::{FileId, ItemId, Symbol, SymbolTable};

use crate::modules::item_tree::{Item, ItemTree, Visibility};
use crate::modules::module_scope::ModuleScope;

/// The modules of a program, by path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Modules {
    files: BTreeMap<String, FileId>,
    library: Vec<FileId>,
}

impl Modules {
    /// Adds the module `path`, such as `domain/order`. Returns the file it had before.
    pub fn insert(&mut self, path: impl Into<String>, file: FileId) -> Option<FileId> {
        self.files.insert(path.into(), file)
    }

    /// The file of a module.
    #[must_use]
    pub fn find(&self, path: &str) -> Option<FileId> {
        self.files.get(path).copied()
    }

    /// Remembers that a file belongs to the standard library, and not to the package that is
    /// compiled.
    pub fn add_to_library(&mut self, file: FileId) {
        self.library.push(file);
    }

    /// Whether a file belongs to the standard library.
    #[must_use]
    pub fn is_in_library(&self, file: FileId) -> bool {
        self.library.contains(&file)
    }

    /// All modules, sorted by path.
    pub fn iter(&self) -> impl Iterator<Item = (&str, FileId)> {
        self.files.iter().map(|(path, file)| (path.as_str(), *file))
    }
}

/// What every step needs to know about the whole program.
#[derive(Clone, Copy)]
pub struct Program<'program> {
    /// All names.
    pub symbols: &'program SymbolTable,
    /// All modules.
    pub modules: &'program Modules,
    /// The declarations of a file.
    pub trees: &'program dyn Fn(FileId) -> &'program ItemTree,
}

impl<'program> Program<'program> {
    /// Looks up a declaration.
    #[must_use]
    pub fn item(&self, id: ItemId) -> Option<&'program Item> {
        (self.trees)(id.file).item(id)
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
    /// The names that every module can use. The prelude itself and the modules that it
    /// imports have none.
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
    /// A trait.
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

    /// The module with the functions of the type, such as `std/string` (MOD-19).
    #[must_use]
    pub fn module(self) -> String {
        format!("std/{}", self.name().to_lowercase())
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

impl Names<'_> {
    /// What `name` stands for, apart from local variables and type parameters.
    #[must_use]
    pub fn find(&self, name: Symbol) -> Option<Definition> {
        let in_prelude = || {
            let found = self.prelude?.find(name)?;
            let item = match found {
                Definition::Function(item)
                | Definition::Const(item)
                | Definition::Type(item)
                | Definition::Trait(item)
                | Definition::Effect(item) => self.program.item(item)?,
                Definition::Module(_)
                | Definition::Primitive(_)
                | Definition::Array
                | Definition::Error(_) => return None,
            };
            (item.visibility != Visibility::Private).then_some(found)
        };
        let built_in = || match &*self.program.text(name) {
            "Array" => Some(Definition::Array),
            name => Primitive::named(name).map(Definition::Primitive),
        };
        (self.own.find(name)).or_else(in_prelude).or_else(built_in)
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
