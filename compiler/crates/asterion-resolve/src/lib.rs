//! Finds out what every name in a program refers to.

mod code;
mod cycles;
mod item_tree;
mod lowering;
mod module_scope;
mod names;
mod signature;
mod source_map;
mod suggest;
mod types;
mod unused;

pub use code::{
    Argument, Arm, BinaryOperator, Body, Clause, Closure, Expr, ExprId, FieldPattern, FieldValue,
    Literal, Local, LocalId, Located, Mutability, Pattern, PatternId, Rest, Sign, Statement,
    TextPart, UnaryOperator,
};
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
pub use types::{EffectRef, FunctionType, Mode, ParamId, Row, TypeId, TypeRef};
pub use unused::unused_imports;
