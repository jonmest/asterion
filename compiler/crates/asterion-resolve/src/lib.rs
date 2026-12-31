//! Finds out what every name in a program refers to.
//!
//! The steps build on each other, and each one needs as little as possible, so that an edit repeats
//! only a few of them (PAT-02):
//! 1. [`item_tree`] lists the imports and declarations of one file.
//! 2. [`module_scope`] finds the names that a module can use, from the lists of its imports.
//! 3. [`signature`] and [`body`] resolve one declaration.
//!
//! Nothing here contains positions in the text. [`SourceMap`] finds them for diagnostics (PAT-01).

mod code;
mod constructors;
mod defaults;
mod derive;
mod lowering;
mod members;
mod modules;
mod operations;
mod signature;
mod source_map;
mod types;

pub use code::body::body;
pub use code::literals::plain_text;
pub use code::operators::{BinaryOperator, UnaryOperator};
pub use code::pattern_tree::{FieldPattern, Pattern, Rest, Shadowed, Sign, TextPattern};
pub use code::patterns::steps::{NoSteps, Step, code_in, foreign_name, steps_of};
pub use code::tree::{
    Argument, Arm, Body, Clause, ClauseForm, Closure, ClosureForm, ClosureParameter, Expr, ExprId,
    FieldValue, FunctionOwner, Literal, Local, LocalId, Located, Mutability, NamedField, NamedPart,
    PatternId, Piped, ReturnClause, Statement, TextPart,
};
pub use constructors::{opaque_type, unknown_variant};
pub use defaults::{DefaultValue, ParameterDefault};
pub use derive::signature::AfterDeriving;
pub use modules::checks::cycles::import_cycles;
pub use modules::checks::unused::unused_imports;
pub use modules::elsewhere::{
    TraitElsewhere, Written, importable_paths, trait_elsewhere, usable_modules,
};
pub use modules::item_tree::{
    Abstraction, Foreign, Import, ImportedName, Item, ItemKind, ItemTree, TypeShape, Visibility,
    item_tree, item_tree_with,
};
pub use modules::layers::{Foreign as LayerForeign, Layer, LayerDenial};
pub use modules::module_scope::{ModuleScope, module_scope};
pub use modules::names::{BuiltIn, Constructor, Definition, Mentions, Names, Primitive, Program};
pub use modules::of_types::{Before, CalledOn, OfType, Owner, comes_with};
pub use modules::other_names::{OtherName, called, snake_case, with_variant};
pub use modules::packages::{Modules, Offer, OnlyForTests, PackageId};
pub use modules::passed_on::Given;
pub use modules::suggest::{Listing, did_you_mean, either, nearest, similar, with_names};
pub use modules::targets::{PackageTarget, PackageTargets, TargetDenial};
pub use operations::Operation;
pub use signature::{
    AssociatedType, Binding, Bound, Derived, Enclosing, Field, FunctionSignature, Generic, Head,
    Implementation, Parameter, Payload, Signature, SignatureKind, Signatures, Takes, Trait,
    TypeDefinition, ValuesFrom, Variant, owner_of, signature,
};
pub use source_map::{
    Author, Declaration, Member, SourceMap, declarations, declarations_with, imported_paths,
    places_of_imports,
};
pub use types::{
    Declared, EffectNames, EffectRef, FunctionType, MAIN, Mode, NameStyle, Outside, PUBLIC_MAIN,
    ParamId, Row, Target, TraitNames, TypeId, TypeRef, copy_effect, copy_row, copy_type,
    stands_for_itself,
};
