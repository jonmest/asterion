//! Typed access to the syntax tree. Every part can be missing, because the code may be incomplete.

#[rustfmt::skip]
mod generated;
mod methods;
mod node;
mod support;

pub use generated::{
    Arg, ArgList, ArrayExpr, Assignment, AssocBinding, AssocType, BinaryExpr, BindPat, Block,
    BlockArg, Bound, BreakExpr, BuiltInType, CallExpr, Clause, ClauseList, ClosureExpr,
    ClosureParam, ClosureParamList, Const, ContinueExpr, DeferStmt, DerivedSetting, DerivedTrait,
    DerivingClause, Effect, EffectRef, Error, Expr, ExprStmt, Extern, Field, FieldExpr, FieldList,
    Fn, FnType, ForExpr, GenericParam, GenericParams, Guard, HandleExpr, IfExpr, Impl, Import,
    ImportList, ImportName, IndexExpr, Interpolation, Item, LetCondition, LetStmt, ListPat,
    Literal, LiteralPat, MatchArm, MatchArmList, MatchExpr, MemberList, ModeType, NameExpr,
    NamedFieldExpr, OrPat, OutsideName, Param, ParamList, ParenExpr, PathType, Pattern,
    PatternList, PipeExpr, QuestionExpr, RecordExpr, RecordExprField, RecordExprFields, RecordPat,
    RecordPatField, RestExpr, RestPat, ReturnClause, ReturnExpr, Row, SelfParam, SourceFile,
    Statement, StopExpr, StringLit, TemplateExpr, Test, TextPat, Trait, TraitParts, TupleExpr,
    TuplePat, TupleType, Type, TypeArgs, TypeDecl, TypeName, UnaryExpr, UpdateExpr, ValuesFrom,
    Variant, VariantPat, Visibility, WhileExpr, WildcardPat, WithStmt,
};
pub use node::AstNode;
pub use support::Children;
