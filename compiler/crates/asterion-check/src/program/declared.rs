//! The types that declarations name, for targets that lay out values in memory.

use asterion_resolve::{
    FunctionSignature, Generic, Payload, Signature, SignatureKind, TypeDefinition, Variant,
};
use asterion_span::{ItemId, NodeId, Symbol, SymbolTable, UnorderedMap};

use crate::code::effects::generics;
use crate::context::Context;
use crate::declaration;
use crate::traits::functions;
use crate::traits::search::{Need, Search};
use crate::types::ty::{TyId, Types};
use crate::types::unify::Unifier;
use crate::types::written;
use crate::types::written::{Source, Written};

/// The types that a declaration names, as the code that uses it sees them: an alias, and a type
/// that an implementation chooses, are replaced by what they stand for (TYP-13, TYP-34).
#[derive(Debug)]
pub struct DeclaredTypes {
    /// All types in it.
    pub types: Types,
    /// The type parameters that [`Ty::Param`](crate::Ty::Param) refers to by their position. Those
    /// of an effect come before those of its operations (EFF-02).
    pub generics: Vec<Generic>,
    /// What they have to implement, in their order.
    pub needs: Vec<Need>,
    /// The part that depends on what is declared.
    pub kind: DeclaredKind,
}

/// The part of [`DeclaredTypes`] that depends on what is declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredKind {
    /// A function. A value outside of functions is a function without parameters, whose result is
    /// the value.
    Function(FunctionType),
    /// A record, with its fields in the order of the declaration.
    Record(Vec<FieldType>),
    /// A sum type, with its variants in the order of the declaration.
    Sum(Vec<VariantType>),
    /// An `opaque` type around a type that is not written out as a record or sum type. Its values
    /// look the same as those of that type while the program runs (MOD-16).
    Wrapper(TyId),
    /// An effect, with its operations in the order of the declaration.
    Effect(Vec<OperationType>),
}

/// The types of the parameters and of the result of a function or an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionType {
    /// The types of its parameters, without `local` and `kept` (MODE-41).
    pub parameters: Box<[TyId]>,
    /// The type of its result.
    pub result: TyId,
}

/// A field of a record or of a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldType {
    /// Its name. Fields without a name are called `_0`, `_1`, and so on.
    pub name: Symbol,
    /// Its type.
    pub ty: TyId,
}

/// A variant of a sum type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantType {
    /// Its name.
    pub name: Symbol,
    /// Its fields, in the order of the declaration.
    pub fields: Vec<FieldType>,
}

/// An operation of an effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationType {
    /// Its name.
    pub name: Symbol,
    /// The names of its own type parameters (EFF-02). Its types can also name those of the effect.
    pub type_parameters: Vec<Symbol>,
    /// The types of its parameters and of its result.
    pub function: FunctionType,
    /// The type of its error, if it can fail (EFF-44).
    pub failure: Option<TyId>,
}

/// The types that a function, a value outside of functions, a record, a sum type, an `opaque` type,
/// or an effect names. `None` for other declarations, for an alias, because code names the type
/// that it stands for instead (TYP-13), and if a type is too large to be written out (ARC-20).
#[must_use]
pub fn declared_types(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
) -> Option<DeclaredTypes> {
    let all = generics::all_generics(signature);
    let mut unifier = Unifier::default();
    let arguments = declaration::own_parameters(item, signature, context, &mut unifier.types);
    let source = generics::source(signature, &all, &arguments);
    let symbols = context.program().symbols;
    let fail = context.fail();
    let mut kind = Written::silent(*context, item, &mut unifier.types, |written| {
        written_kind(written, &signature.kind, source, symbols, fail)
    })?;
    // As in code, an associated type is the type that an implementation chooses for it: `Self.Item`
    // in an implementation, and one of a type parameter if an implementation for every type says it
    // (TYP-34). The checker reports the types that cannot be found.
    let with_all = generics::with_all_generics(signature, &all);
    let mut search = Search::new(*context, &with_all, &mut unifier);
    for ty in types_in(&mut kind) {
        *ty = search
            .simplify(*ty, NodeId::ROOT, &mut Vec::new())
            .unwrap_or(*ty);
    }
    let types = finished(&mut kind, &unifier)?;
    let needs = if let SignatureKind::Effect(_) = &signature.kind {
        generics::needs_of(&all, 0, context)
    } else {
        functions::needs(item, signature, context)
    };
    Some(DeclaredTypes {
        types,
        generics: all.into_owned(),
        needs,
        kind,
    })
}

/// The types as they are written in the declaration. `fail` is the effect `Fail`, which marks the
/// operations that can fail (EFF-44).
fn written_kind(
    written: &mut Written<'_, '_>,
    kind: &SignatureKind,
    source: Source<'_>,
    symbols: &SymbolTable,
    fail: Option<ItemId>,
) -> Option<DeclaredKind> {
    let declared = match kind {
        SignatureKind::Function(function) => {
            DeclaredKind::Function(function_type(written, function, source))
        }
        SignatureKind::Const(ty) => DeclaredKind::Function(FunctionType {
            parameters: Box::default(),
            result: written.ty(*ty, source),
        }),
        SignatureKind::Type(TypeDefinition::Record(fields), _) => {
            let fields = fields.iter().map(|field| FieldType {
                name: field.name,
                ty: written.ty(field.ty, source),
            });
            DeclaredKind::Record(fields.collect())
        }
        SignatureKind::Type(TypeDefinition::Sum(variants), _) => {
            let variants = variants
                .iter()
                .map(|variant| variant_type(written, variant, source, symbols));
            DeclaredKind::Sum(variants.collect())
        }
        SignatureKind::Type(TypeDefinition::Wrapper(ty), _) => {
            DeclaredKind::Wrapper(written.ty(*ty, source))
        }
        SignatureKind::Effect(operations) => {
            let operations = operations.iter().map(|operation| {
                let effects = operation.function.effects.effects.iter();
                let mut failure = effects.filter(|effect| Some(effect.effect) == fail);
                let error = failure.find_map(|effect| effect.arguments.first());
                OperationType {
                    name: operation.name,
                    type_parameters: operation.generics.iter().map(|own| own.name).collect(),
                    function: function_type(written, &operation.function, source),
                    failure: error.map(|error| written.ty(*error, source)),
                }
            });
            DeclaredKind::Effect(operations.collect())
        }
        SignatureKind::Type(TypeDefinition::Alias(_), _)
        | SignatureKind::Test
        | SignatureKind::Trait(_)
        | SignatureKind::TraitName(_)
        | SignatureKind::Impl(_)
        | SignatureKind::EffectName(_)
        | SignatureKind::Unsupported => return None,
    };
    Some(declared)
}

fn function_type(
    written: &mut Written<'_, '_>,
    function: &FunctionSignature,
    source: Source<'_>,
) -> FunctionType {
    let types = written::function_types(written, function, source);
    FunctionType {
        parameters: types.parameters,
        result: types.result,
    }
}

/// The fields of a variant. Those without a name are called `_0`, `_1`, and so on, as in the shapes
/// of values that cross to foreign code.
fn variant_type(
    written: &mut Written<'_, '_>,
    variant: &Variant,
    source: Source<'_>,
    symbols: &SymbolTable,
) -> VariantType {
    let fields = match &variant.payload {
        Payload::Nothing => Vec::new(),
        Payload::Positional(types) => {
            let positions = types.iter().enumerate();
            let fields = positions.map(|(position, ty)| FieldType {
                name: symbols.intern(&format!("_{position}")),
                ty: written.ty(*ty, source),
            });
            fields.collect()
        }
        Payload::Labeled(fields) => {
            let fields = fields.iter().map(|field| FieldType {
                name: field.name,
                ty: written.ty(field.ty, source),
            });
            fields.collect()
        }
    };
    VariantType {
        name: variant.name,
        fields,
    }
}

/// Replaces the variables that are left where an implementation with type parameters chose a type,
/// as in `impl[T] Source for Shelf[T] { type Item = T }`. The types go to a new arena. Returns
/// `None` if a type is too large for that.
fn finished(kind: &mut DeclaredKind, unifier: &Unifier) -> Option<Types> {
    let mut types = Types::default();
    let mut done = UnorderedMap::default();
    for ty in types_in(kind) {
        *ty = unifier.finish(*ty, &mut types, &mut done, 0).ok()?;
    }
    Some(types)
}

/// Each type in `kind`, to change it.
fn types_in(kind: &mut DeclaredKind) -> Vec<&mut TyId> {
    match kind {
        DeclaredKind::Function(function) => types_of(function),
        DeclaredKind::Record(fields) => types_of_fields(fields),
        DeclaredKind::Sum(variants) => {
            let variants = variants.iter_mut();
            let fields = variants.map(|variant| variant.fields.as_mut_slice());
            fields.flat_map(types_of_fields).collect()
        }
        DeclaredKind::Wrapper(ty) => vec![ty],
        DeclaredKind::Effect(operations) => {
            let operations = operations.iter_mut();
            let types = operations.flat_map(|operation| {
                let failure = operation.failure.iter_mut();
                types_of(&mut operation.function).into_iter().chain(failure)
            });
            types.collect()
        }
    }
}

fn types_of(function: &mut FunctionType) -> Vec<&mut TyId> {
    let parameters = function.parameters.iter_mut();
    parameters.chain([&mut function.result]).collect()
}

fn types_of_fields(fields: &mut [FieldType]) -> Vec<&mut TyId> {
    fields.iter_mut().map(|field| &mut field.ty).collect()
}
