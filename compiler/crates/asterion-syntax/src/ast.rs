//! Typed access to the syntax tree. Every part can be missing, because the code may be incomplete.

#[rustfmt::skip]
mod generated;
mod support;

use crate::SyntaxNode;

pub use generated::{
    Arg, ArgList, ArrayExpr, Assignment, AssocBinding, AssocType, BinaryExpr, BindPat, Block,
    Bound, BreakExpr, CallExpr, Clause, ClauseList, ClosureExpr, ClosureParam, ClosureParamList,
    Const, ContinueExpr, DeferStmt, DerivedTrait, DerivingClause, Effect, EffectRef, Error, Expr,
    ExprStmt, Extern, Field, FieldExpr, FieldList, Fn, FnType, ForExpr, GenericParam,
    GenericParams, Guard, HandleExpr, HoleExpr, IfExpr, Impl, Import, ImportList, ImportName,
    IndexExpr, Interpolation, Item, LetCondition, LetStmt, Literal, LiteralPat, MatchArm,
    MatchArmList, MatchExpr, MemberList, ModeType, NameExpr, OrPat, Param, ParamList, ParenExpr,
    PathType, Pattern, PatternList, PipeExpr, QuestionExpr, RecordExpr, RecordExprField,
    RecordExprFields, RecordPat, RecordPatField, RestPat, ReturnClause, ReturnExpr, Row, SelfParam,
    SourceFile, Stage, Statement, StringLit, TemplateExpr, Test, Trait, TryExpr, TupleExpr,
    TuplePat, TupleType, Type, TypeArgs, TypeDecl, TypeName, UnaryExpr, UpdateExpr, Variant,
    VariantPat, Visibility, WhileExpr, WildcardPat,
};
pub use support::Children;

/// A node whose kind is known.
pub trait AstNode: Sized {
    /// Wraps `syntax` if it has the right kind.
    fn cast(syntax: SyntaxNode) -> Option<Self>;

    /// The node itself.
    fn syntax(&self) -> &SyntaxNode;
}
