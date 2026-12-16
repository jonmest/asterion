//! Finds out what every name in a program refers to.
//!
//! The steps build on each other, and each one needs as little as possible, so that an edit repeats
//! only a few of them (PAT-02):
//! 1. [`item_tree`] lists the imports and declarations of one file.
//! 2. [`module_scope`] finds the names that a module can use, from the lists of its imports.
//! 3. [`signature`] and [`body`] resolve one declaration.
//!
//! Nothing here contains positions in the text. [`SourceMap`] finds them for diagnostics (PAT-01).

mod body;
mod code;
mod constructors;
mod control;
mod cycles;
mod expressions;
mod item_tree;
mod literals;
mod lowering;
mod module_scope;
mod names;
mod paths;
mod patterns;
mod signature;
mod source_map;
mod suggest;
mod types;
mod unused;

pub use body::body;
pub use code::{
    Argument, Arm, BinaryOperator, Body, Clause, Closure, Expr, ExprId, FieldPattern, FieldValue,
    Literal, Local, LocalId, Located, Mutability, Pattern, PatternId, Rest, Sign, Statement,
    TextPart, UnaryOperator,
};
pub use constructors::unknown_variant;
pub use cycles::import_cycles;
pub use item_tree::{
    Abstraction, Import, ImportedName, Item, ItemKind, ItemTree, TypeShape, Visibility, item_tree,
};
pub use module_scope::{ModuleScope, module_scope};
pub use names::{Constructor, Definition, Modules, Names, Primitive, Program};
pub use signature::{
    Bound, Derived, Field, FunctionSignature, Generic, Parameter, Payload, Signature,
    SignatureKind, TypeDefinition, Variant, signature,
};
pub use source_map::{Declaration, SourceMap, declarations};
pub use suggest::did_you_mean;
pub use types::{EffectRef, FunctionType, Mode, ParamId, Row, TypeId, TypeRef};
pub use unused::unused_imports;
