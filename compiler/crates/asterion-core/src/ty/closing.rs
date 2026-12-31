//! Which types have something in their values that is closed as soon as nobody has it any more (decision 0121).

use asterion_span::{FileId, ItemId, UnorderedMap};

use crate::ty::{Definition, Ty, TypeDeclaration};

/// What in the values of a type can be closed as soon as nobody has it any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closing {
    /// A value of a type of the standard library with this name, such as `File`.
    Library(String),
    /// What a function captured.
    Function,
    /// What this type parameter stands for, inside of another type.
    Parameter(String),
    /// What an implementation chooses, or something that nobody knows.
    Unknown,
}

/// The types of a program, for the question what in their values can be closed.
pub struct Declarations<'types> {
    /// Each by its ID.
    pub types: &'types UnorderedMap<ItemId, &'types TypeDeclaration>,
    /// Whether a file belongs to the standard library.
    pub is_library: &'types dyn Fn(FileId) -> bool,
    /// What modules of the standard library call the type of something that the runtime library closes.
    pub held: &'types str,
}

impl Declarations<'_> {
    /// What in the values of a type can be closed, if anything can: what the runtime library holds, such as a file or a
    /// connection, and what a function captured. Tasks and channels are functions too.
    #[must_use]
    pub fn closing(&self, ty: &Ty) -> Option<Closing> {
        let mut seen = Vec::new();
        Search {
            all: self,
            seen: &mut seen,
        }
        .of(ty, Parameters::Anything)
    }

    /// [`Declarations::closing`] for the values of a declared type, whatever its type parameters stand for.
    #[must_use]
    pub fn closing_in(&self, id: ItemId) -> Option<Closing> {
        let mut seen = Vec::new();
        Search {
            all: self,
            seen: &mut seen,
        }
        .declared(id)
    }

    /// Whether the values of a type are something of the runtime library that notices when nobody has it any more. In
    /// the standard library, such a type has the name `Held`, or it is a record without fields, as a lock is.
    fn is_held(&self, declaration: &TypeDeclaration) -> bool {
        let has_no_fields =
            matches!(&declaration.definition, Definition::Record(fields) if fields.is_empty());
        (self.is_library)(declaration.id.file) && (has_no_fields || declaration.name == self.held)
    }
}

/// What the type parameters in a type stand for.
#[derive(Clone, Copy)]
enum Parameters {
    /// Types that nobody knows here.
    Anything,
    /// The type is in a declaration, and the arguments for its type parameters are looked at where it is used.
    LookedAt,
}

struct Search<'search> {
    all: &'search Declarations<'search>,
    /// The declarations that were looked at.
    seen: &'search mut Vec<ItemId>,
}

impl Search<'_> {
    fn of(&mut self, ty: &Ty, parameters: Parameters) -> Option<Closing> {
        match ty {
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::Unit
            | Ty::Never
            | Ty::String
            | Ty::Row(_)
            | Ty::Effect { .. } => None,
            Ty::Function { .. } => Some(Closing::Function),
            // What an implementation chooses is not among the arguments.
            Ty::Associated(_) => Some(Closing::Unknown),
            Ty::Parameter(name) => match parameters {
                Parameters::Anything => Some(Closing::Parameter(name.clone())),
                Parameters::LookedAt => None,
            },
            Ty::Array(element) => self.of(element, parameters),
            Ty::Tuple(parts) => self.any(parts.iter(), parameters),
            Ty::Named { id, arguments, .. } => {
                let given = self.any(arguments.iter(), parameters);
                given.or_else(|| self.declared(*id))
            }
        }
    }

    /// `of` for what a declaration says of its values.
    fn declared(&mut self, id: ItemId) -> Option<Closing> {
        let Some(declaration) = self.all.types.get(&id).copied() else {
            return Some(Closing::Unknown);
        };
        let of_library = || Closing::Library(declaration.name.clone());
        if self.all.is_held(declaration) {
            return Some(of_library());
        }
        if self.seen.contains(&id) {
            return None;
        }
        self.seen.push(id);
        let inside = Parameters::LookedAt;
        let found = match &declaration.definition {
            Definition::Record(fields) => self.any(fields.iter().map(|field| &field.ty), inside),
            Definition::Sum(variants) => {
                let fields = variants.iter().flat_map(|variant| &variant.fields);
                self.any(fields.map(|field| &field.ty), inside)
            }
            Definition::Wrapper(inner) => self.of(inner, inside),
        };
        // People know a type of the library by its name, and not what is inside of it.
        if (self.all.is_library)(id.file) {
            found.map(|_| of_library())
        } else {
            found
        }
    }

    fn any<'ty>(
        &mut self,
        types: impl Iterator<Item = &'ty Ty>,
        parameters: Parameters,
    ) -> Option<Closing> {
        let mut types = types;
        types.find_map(|ty| self.of(ty, parameters))
    }
}
