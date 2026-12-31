// Generated from `syntax.toml` by `cargo xtask codegen`. Do not edit.

use super::{AstNode, Children, support};
use crate::{SyntaxKind, SyntaxNode, SyntaxToken};

/// A `Arg` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Arg {
    syntax: SyntaxNode,
}

impl AstNode for Arg {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Arg).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Arg {
    /// The gap, if present.
    #[must_use]
    pub fn gap(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::Underscore)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `ArgList` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArgList {
    syntax: SyntaxNode,
}

impl AstNode for ArgList {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ArgList).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ArgList {
    /// The arguments, if present.
    #[must_use]
    pub fn arguments(&self) -> Children<Arg> {
        support::children(&self.syntax)
    }
}

/// A `ArrayExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArrayExpr {
    syntax: SyntaxNode,
}

impl AstNode for ArrayExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ArrayExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ArrayExpr {
    /// The elements, if present.
    #[must_use]
    pub fn elements(&self) -> Children<Expr> {
        support::children(&self.syntax)
    }
    /// The rest, if present.
    #[must_use]
    pub fn rest(&self) -> Option<RestExpr> {
        support::child(&self.syntax, 0)
    }
}

/// A `Assignment` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Assignment {
    syntax: SyntaxNode,
}

impl AstNode for Assignment {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Assignment).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Assignment {
    /// The place, if present.
    #[must_use]
    pub fn place(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 1)
    }
}

/// A `AssocBinding` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssocBinding {
    syntax: SyntaxNode,
}

impl AstNode for AssocBinding {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::AssocBinding).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl AssocBinding {
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
}

/// A `AssocType` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssocType {
    syntax: SyntaxNode,
}

impl AstNode for AssocType {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::AssocType).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl AssocType {
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
}

/// A `BinaryExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BinaryExpr {
    syntax: SyntaxNode,
}

impl AstNode for BinaryExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::BinaryExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl BinaryExpr {
    /// The left, if present.
    #[must_use]
    pub fn left(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The right, if present.
    #[must_use]
    pub fn right(&self) -> Option<Expr> {
        support::child(&self.syntax, 1)
    }
}

/// A `BindPat` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BindPat {
    syntax: SyntaxNode,
}

impl AstNode for BindPat {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::BindPat).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl BindPat {
    /// The mutable, if present.
    #[must_use]
    pub fn mutable(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::MutKw)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The pattern, if present.
    #[must_use]
    pub fn pattern(&self) -> Option<Pattern> {
        support::child(&self.syntax, 0)
    }
}

/// A `Block` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Block {
    syntax: SyntaxNode,
}

impl AstNode for Block {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Block).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Block {
    /// The statements, if present.
    #[must_use]
    pub fn statements(&self) -> Children<Statement> {
        support::children(&self.syntax)
    }
}

/// A `BlockArg` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BlockArg {
    syntax: SyntaxNode,
}

impl AstNode for BlockArg {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::BlockArg).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl BlockArg {
    /// The body, if present.
    #[must_use]
    pub fn body(&self) -> Option<Block> {
        support::child(&self.syntax, 0)
    }
}

/// A `Bound` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Bound {
    syntax: SyntaxNode,
}

impl AstNode for Bound {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Bound).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Bound {
    /// The bindings, if present.
    #[must_use]
    pub fn bindings(&self) -> Children<AssocBinding> {
        support::children(&self.syntax)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<TypeName> {
        support::child(&self.syntax, 0)
    }
}

/// A `BreakExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BreakExpr {
    syntax: SyntaxNode,
}

impl AstNode for BreakExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::BreakExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

/// A `BuiltInType` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BuiltInType {
    syntax: SyntaxNode,
}

impl AstNode for BuiltInType {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::BuiltInType).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl BuiltInType {
    /// The generics, if present.
    #[must_use]
    pub fn generics(&self) -> Option<GenericParams> {
        support::child(&self.syntax, 0)
    }
    /// The lower, if present.
    #[must_use]
    pub fn lower(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The upper, if present.
    #[must_use]
    pub fn upper(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
    /// The visibility, if present.
    #[must_use]
    pub fn visibility(&self) -> Option<Visibility> {
        support::child(&self.syntax, 0)
    }
}

/// A `CallExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CallExpr {
    syntax: SyntaxNode,
}

impl AstNode for CallExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::CallExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl CallExpr {
    /// The arguments, if present.
    #[must_use]
    pub fn arguments(&self) -> Option<ArgList> {
        support::child(&self.syntax, 0)
    }
    /// The block, if present.
    #[must_use]
    pub fn block(&self) -> Option<BlockArg> {
        support::child(&self.syntax, 0)
    }
    /// The function, if present.
    #[must_use]
    pub fn function(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `Clause` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Clause {
    syntax: SyntaxNode,
}

impl AstNode for Clause {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Clause).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Clause {
    /// The assignment, if present.
    #[must_use]
    pub fn assignment(&self) -> Option<Assignment> {
        support::child(&self.syntax, 0)
    }
    /// The body, if present.
    #[must_use]
    pub fn body(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The effect, if present.
    #[must_use]
    pub fn effect(&self) -> Option<EffectRef> {
        support::child(&self.syntax, 0)
    }
    /// The operation, if present.
    #[must_use]
    pub fn operation(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The params, if present.
    #[must_use]
    pub fn params(&self) -> Option<PatternList> {
        support::child(&self.syntax, 0)
    }
}

/// A `ClauseList` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClauseList {
    syntax: SyntaxNode,
}

impl AstNode for ClauseList {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ClauseList).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ClauseList {
    /// The clauses, if present.
    #[must_use]
    pub fn clauses(&self) -> Children<Clause> {
        support::children(&self.syntax)
    }
    /// The return clause, if present.
    #[must_use]
    pub fn return_clause(&self) -> Option<ReturnClause> {
        support::child(&self.syntax, 0)
    }
}

/// A `ClosureExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClosureExpr {
    syntax: SyntaxNode,
}

impl AstNode for ClosureExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ClosureExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ClosureExpr {
    /// The assignment, if present.
    #[must_use]
    pub fn assignment(&self) -> Option<Assignment> {
        support::child(&self.syntax, 0)
    }
    /// The body, if present.
    #[must_use]
    pub fn body(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The effects, if present.
    #[must_use]
    pub fn effects(&self) -> Option<Row> {
        support::child(&self.syntax, 0)
    }
    /// The params, if present.
    #[must_use]
    pub fn params(&self) -> Option<ClosureParamList> {
        support::child(&self.syntax, 0)
    }
    /// The return type, if present.
    #[must_use]
    pub fn return_type(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
}

/// A `ClosureParam` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClosureParam {
    syntax: SyntaxNode,
}

impl AstNode for ClosureParam {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ClosureParam).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ClosureParam {
    /// The annotation, if present.
    #[must_use]
    pub fn annotation(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
    /// The pattern, if present.
    #[must_use]
    pub fn pattern(&self) -> Option<Pattern> {
        support::child(&self.syntax, 0)
    }
}

/// A `ClosureParamList` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClosureParamList {
    syntax: SyntaxNode,
}

impl AstNode for ClosureParamList {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ClosureParamList).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ClosureParamList {
    /// The params, if present.
    #[must_use]
    pub fn params(&self) -> Children<ClosureParam> {
        support::children(&self.syntax)
    }
}

/// A `Const` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Const {
    syntax: SyntaxNode,
}

impl AstNode for Const {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Const).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Const {
    /// The annotation, if present.
    #[must_use]
    pub fn annotation(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The visibility, if present.
    #[must_use]
    pub fn visibility(&self) -> Option<Visibility> {
        support::child(&self.syntax, 0)
    }
}

/// A `ContinueExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContinueExpr {
    syntax: SyntaxNode,
}

impl AstNode for ContinueExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ContinueExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

/// A `DeferStmt` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeferStmt {
    syntax: SyntaxNode,
}

impl AstNode for DeferStmt {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::DeferStmt).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl DeferStmt {
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `DerivedSetting` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DerivedSetting {
    syntax: SyntaxNode,
}

impl AstNode for DerivedSetting {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::DerivedSetting).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl DerivedSetting {
    /// The label, if present.
    #[must_use]
    pub fn label(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The text, if present.
    #[must_use]
    pub fn text(&self) -> Option<StringLit> {
        support::child(&self.syntax, 0)
    }
    /// The word, if present.
    #[must_use]
    pub fn word(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
}

/// A `DerivedTrait` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DerivedTrait {
    syntax: SyntaxNode,
}

impl AstNode for DerivedTrait {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::DerivedTrait).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl DerivedTrait {
    /// The function, if present.
    #[must_use]
    pub fn function(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<TypeName> {
        support::child(&self.syntax, 0)
    }
    /// The settings, if present.
    #[must_use]
    pub fn settings(&self) -> Children<DerivedSetting> {
        support::children(&self.syntax)
    }
}

/// A `DerivingClause` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DerivingClause {
    syntax: SyntaxNode,
}

impl AstNode for DerivingClause {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::DerivingClause).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl DerivingClause {
    /// The traits, if present.
    #[must_use]
    pub fn traits(&self) -> Children<DerivedTrait> {
        support::children(&self.syntax)
    }
}

/// A `Effect` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Effect {
    syntax: SyntaxNode,
}

impl AstNode for Effect {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Effect).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Effect {
    /// The alias, if present.
    #[must_use]
    pub fn alias(&self) -> Option<Row> {
        support::child(&self.syntax, 0)
    }
    /// The deriving, if present.
    #[must_use]
    pub fn deriving(&self) -> Option<DerivingClause> {
        support::child(&self.syntax, 0)
    }
    /// The generics, if present.
    #[must_use]
    pub fn generics(&self) -> Option<GenericParams> {
        support::child(&self.syntax, 0)
    }
    /// The members, if present.
    #[must_use]
    pub fn members(&self) -> Option<MemberList> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
    /// The visibility, if present.
    #[must_use]
    pub fn visibility(&self) -> Option<Visibility> {
        support::child(&self.syntax, 0)
    }
}

/// A `EffectRef` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EffectRef {
    syntax: SyntaxNode,
}

impl AstNode for EffectRef {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::EffectRef).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl EffectRef {
    /// The arguments, if present.
    #[must_use]
    pub fn arguments(&self) -> Option<TypeArgs> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<TypeName> {
        support::child(&self.syntax, 0)
    }
}

/// A `Error` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Error {
    syntax: SyntaxNode,
}

impl AstNode for Error {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Error).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

/// A `ExprStmt` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExprStmt {
    syntax: SyntaxNode,
}

impl AstNode for ExprStmt {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ExprStmt).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ExprStmt {
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `Extern` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Extern {
    syntax: SyntaxNode,
}

impl AstNode for Extern {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Extern).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Extern {
    /// The members, if present.
    #[must_use]
    pub fn members(&self) -> Option<MemberList> {
        support::child(&self.syntax, 0)
    }
    /// The source, if present.
    #[must_use]
    pub fn source(&self) -> Option<StringLit> {
        support::child(&self.syntax, 1)
    }
    /// The target, if present.
    #[must_use]
    pub fn target(&self) -> Option<StringLit> {
        support::child(&self.syntax, 0)
    }
}

/// A `Field` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Field {
    syntax: SyntaxNode,
}

impl AstNode for Field {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Field).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Field {
    /// The annotation, if present.
    #[must_use]
    pub fn annotation(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The outside, if present.
    #[must_use]
    pub fn outside(&self) -> Option<OutsideName> {
        support::child(&self.syntax, 0)
    }
}

/// A `FieldExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FieldExpr {
    syntax: SyntaxNode,
}

impl AstNode for FieldExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::FieldExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl FieldExpr {
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `FieldList` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FieldList {
    syntax: SyntaxNode,
}

impl AstNode for FieldList {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::FieldList).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl FieldList {
    /// The fields, if present.
    #[must_use]
    pub fn fields(&self) -> Children<Field> {
        support::children(&self.syntax)
    }
}

/// A `Fn` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fn {
    syntax: SyntaxNode,
}

impl AstNode for Fn {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Fn).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Fn {
    /// The body, if present.
    #[must_use]
    pub fn body(&self) -> Option<Block> {
        support::child(&self.syntax, 0)
    }
    /// The effects, if present.
    #[must_use]
    pub fn effects(&self) -> Option<Row> {
        support::child(&self.syntax, 0)
    }
    /// The generics, if present.
    #[must_use]
    pub fn generics(&self) -> Option<GenericParams> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The params, if present.
    #[must_use]
    pub fn params(&self) -> Option<ParamList> {
        support::child(&self.syntax, 0)
    }
    /// The return type, if present.
    #[must_use]
    pub fn return_type(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
    /// The visibility, if present.
    #[must_use]
    pub fn visibility(&self) -> Option<Visibility> {
        support::child(&self.syntax, 0)
    }
}

/// A `FnType` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FnType {
    syntax: SyntaxNode,
}

impl AstNode for FnType {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::FnType).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl FnType {
    /// The effects, if present.
    #[must_use]
    pub fn effects(&self) -> Option<Row> {
        support::child(&self.syntax, 0)
    }
    /// The params, if present.
    #[must_use]
    pub fn params(&self) -> Option<TupleType> {
        support::child(&self.syntax, 0)
    }
    /// The return type, if present.
    #[must_use]
    pub fn return_type(&self) -> Option<Type> {
        support::child(&self.syntax, 1)
    }
}

/// A `ForExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ForExpr {
    syntax: SyntaxNode,
}

impl AstNode for ForExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ForExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ForExpr {
    /// The annotation, if present.
    #[must_use]
    pub fn annotation(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
    /// The body, if present.
    #[must_use]
    pub fn body(&self) -> Option<Block> {
        support::child_behind::<Expr, _>(&self.syntax)
    }
    /// The items, if present.
    #[must_use]
    pub fn items(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The pattern, if present.
    #[must_use]
    pub fn pattern(&self) -> Option<Pattern> {
        support::child(&self.syntax, 0)
    }
}

/// A `GenericParam` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GenericParam {
    syntax: SyntaxNode,
}

impl AstNode for GenericParam {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::GenericParam).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl GenericParam {
    /// The bounds, if present.
    #[must_use]
    pub fn bounds(&self) -> Children<Bound> {
        support::children(&self.syntax)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
    /// The once, if present.
    #[must_use]
    pub fn once(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::OnceKw)
    }
}

/// A `GenericParams` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GenericParams {
    syntax: SyntaxNode,
}

impl AstNode for GenericParams {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::GenericParams).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl GenericParams {
    /// The of self, if present.
    #[must_use]
    pub fn of_self(&self) -> Children<SelfBound> {
        support::children(&self.syntax)
    }
    /// The params, if present.
    #[must_use]
    pub fn params(&self) -> Children<GenericParam> {
        support::children(&self.syntax)
    }
}

/// A `Guard` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Guard {
    syntax: SyntaxNode,
}

impl AstNode for Guard {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Guard).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Guard {
    /// The condition, if present.
    #[must_use]
    pub fn condition(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `HandleExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HandleExpr {
    syntax: SyntaxNode,
}

impl AstNode for HandleExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::HandleExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl HandleExpr {
    /// The body, if present.
    #[must_use]
    pub fn body(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The clauses, if present.
    #[must_use]
    pub fn clauses(&self) -> Option<ClauseList> {
        support::child(&self.syntax, 0)
    }
}

/// A `IfExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IfExpr {
    syntax: SyntaxNode,
}

impl AstNode for IfExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::IfExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl IfExpr {
    /// The condition, if present.
    #[must_use]
    pub fn condition(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The else block, if present.
    #[must_use]
    pub fn else_block(&self) -> Option<Block> {
        support::child_after(&self.syntax, 1, 1)
    }
    /// The else if, if present.
    #[must_use]
    pub fn else_if(&self) -> Option<IfExpr> {
        support::child_after(&self.syntax, 1, 0)
    }
    /// The let condition, if present.
    #[must_use]
    pub fn let_condition(&self) -> Option<LetCondition> {
        support::child(&self.syntax, 0)
    }
    /// The then block, if present.
    #[must_use]
    pub fn then_block(&self) -> Option<Block> {
        support::child_after(&self.syntax, 1, 0)
    }
}

/// A `Impl` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Impl {
    syntax: SyntaxNode,
}

impl AstNode for Impl {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Impl).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Impl {
    /// The generics, if present.
    #[must_use]
    pub fn generics(&self) -> Option<GenericParams> {
        support::child(&self.syntax, 0)
    }
    /// The members, if present.
    #[must_use]
    pub fn members(&self) -> Option<MemberList> {
        support::child(&self.syntax, 0)
    }
    /// The target, if present.
    #[must_use]
    pub fn target(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
    /// The trait name, if present.
    #[must_use]
    pub fn trait_name(&self) -> Option<TypeName> {
        support::child(&self.syntax, 0)
    }
}

/// A `Import` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Import {
    syntax: SyntaxNode,
}

impl AstNode for Import {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Import).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Import {
    /// The names, if present.
    #[must_use]
    pub fn names(&self) -> Option<ImportList> {
        support::child(&self.syntax, 0)
    }
    /// The path, if present.
    pub fn path(&self) -> impl Iterator<Item = SyntaxToken> + use<> {
        support::tokens(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The visibility, if present.
    #[must_use]
    pub fn visibility(&self) -> Option<Visibility> {
        support::child(&self.syntax, 0)
    }
}

/// A `ImportList` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImportList {
    syntax: SyntaxNode,
}

impl AstNode for ImportList {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ImportList).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ImportList {
    /// The names, if present.
    #[must_use]
    pub fn names(&self) -> Children<ImportName> {
        support::children(&self.syntax)
    }
}

/// A `ImportName` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImportName {
    syntax: SyntaxNode,
}

impl AstNode for ImportName {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ImportName).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ImportName {
    /// The lower, if present.
    #[must_use]
    pub fn lower(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The upper, if present.
    #[must_use]
    pub fn upper(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
}

/// A `IndexExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IndexExpr {
    syntax: SyntaxNode,
}

impl AstNode for IndexExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::IndexExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl IndexExpr {
    /// The index, if present.
    #[must_use]
    pub fn index(&self) -> Option<Expr> {
        support::child(&self.syntax, 1)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `Interpolation` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Interpolation {
    syntax: SyntaxNode,
}

impl AstNode for Interpolation {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Interpolation).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Interpolation {
    /// The pattern, if present.
    #[must_use]
    pub fn pattern(&self) -> Option<Pattern> {
        support::child(&self.syntax, 0)
    }
    /// The rest, if present.
    #[must_use]
    pub fn rest(&self) -> Option<RestPat> {
        support::child(&self.syntax, 0)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `LetCondition` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LetCondition {
    syntax: SyntaxNode,
}

impl AstNode for LetCondition {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::LetCondition).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl LetCondition {
    /// The pattern, if present.
    #[must_use]
    pub fn pattern(&self) -> Option<Pattern> {
        support::child(&self.syntax, 0)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `LetElse` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LetElse {
    syntax: SyntaxNode,
}

impl AstNode for LetElse {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::LetElse).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl LetElse {
    /// The block, if present.
    #[must_use]
    pub fn block(&self) -> Option<Block> {
        support::child(&self.syntax, 0)
    }
}

/// A `LetStmt` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LetStmt {
    syntax: SyntaxNode,
}

impl AstNode for LetStmt {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::LetStmt).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl LetStmt {
    /// The annotation, if present.
    #[must_use]
    pub fn annotation(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
    /// The let else, if present.
    #[must_use]
    pub fn let_else(&self) -> Option<LetElse> {
        support::child(&self.syntax, 0)
    }
    /// The mutable, if present.
    #[must_use]
    pub fn mutable(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::MutKw)
    }
    /// The pattern, if present.
    #[must_use]
    pub fn pattern(&self) -> Option<Pattern> {
        support::child(&self.syntax, 0)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `ListPat` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ListPat {
    syntax: SyntaxNode,
}

impl AstNode for ListPat {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ListPat).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ListPat {
    /// The elements, if present.
    #[must_use]
    pub fn elements(&self) -> Children<Pattern> {
        support::children(&self.syntax)
    }
    /// The rest, if present.
    #[must_use]
    pub fn rest(&self) -> Option<RestPat> {
        support::child(&self.syntax, 0)
    }
}

/// A `Literal` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Literal {
    syntax: SyntaxNode,
}

impl AstNode for Literal {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Literal).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

/// A `LiteralPat` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LiteralPat {
    syntax: SyntaxNode,
}

impl AstNode for LiteralPat {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::LiteralPat).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl LiteralPat {
    /// The text, if present.
    #[must_use]
    pub fn text(&self) -> Option<StringLit> {
        support::child(&self.syntax, 0)
    }
}

/// A `MatchArm` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MatchArm {
    syntax: SyntaxNode,
}

impl AstNode for MatchArm {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::MatchArm).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl MatchArm {
    /// The assignment, if present.
    #[must_use]
    pub fn assignment(&self) -> Option<Assignment> {
        support::child(&self.syntax, 0)
    }
    /// The body, if present.
    #[must_use]
    pub fn body(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The guard, if present.
    #[must_use]
    pub fn guard(&self) -> Option<Guard> {
        support::child(&self.syntax, 0)
    }
    /// The pattern, if present.
    #[must_use]
    pub fn pattern(&self) -> Option<Pattern> {
        support::child(&self.syntax, 0)
    }
}

/// A `MatchArmList` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MatchArmList {
    syntax: SyntaxNode,
}

impl AstNode for MatchArmList {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::MatchArmList).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl MatchArmList {
    /// The arms, if present.
    #[must_use]
    pub fn arms(&self) -> Children<MatchArm> {
        support::children(&self.syntax)
    }
}

/// A `MatchExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MatchExpr {
    syntax: SyntaxNode,
}

impl AstNode for MatchExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::MatchExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl MatchExpr {
    /// The arms, if present.
    #[must_use]
    pub fn arms(&self) -> Option<MatchArmList> {
        support::child(&self.syntax, 0)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `MemberList` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MemberList {
    syntax: SyntaxNode,
}

impl AstNode for MemberList {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::MemberList).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl MemberList {
    /// The built in, if present.
    #[must_use]
    pub fn built_in(&self) -> Children<BuiltInType> {
        support::children(&self.syntax)
    }
    /// The functions, if present.
    #[must_use]
    pub fn functions(&self) -> Children<Fn> {
        support::children(&self.syntax)
    }
    /// The types, if present.
    #[must_use]
    pub fn types(&self) -> Children<AssocType> {
        support::children(&self.syntax)
    }
}

/// A `ModeType` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModeType {
    syntax: SyntaxNode,
}

impl AstNode for ModeType {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ModeType).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ModeType {
    /// The inner, if present.
    #[must_use]
    pub fn inner(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
}

/// A `NameExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NameExpr {
    syntax: SyntaxNode,
}

impl AstNode for NameExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::NameExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

/// A `NamedFieldExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NamedFieldExpr {
    syntax: SyntaxNode,
}

impl AstNode for NamedFieldExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::NamedFieldExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl NamedFieldExpr {
    /// The names, if present.
    pub fn names(&self) -> impl Iterator<Item = SyntaxToken> + use<> {
        support::tokens(&self.syntax, SyntaxKind::LowerIdent)
    }
}

/// A `OrPat` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OrPat {
    syntax: SyntaxNode,
}

impl AstNode for OrPat {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::OrPat).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl OrPat {
    /// The alternatives, if present.
    #[must_use]
    pub fn alternatives(&self) -> Children<Pattern> {
        support::children(&self.syntax)
    }
}

/// A `OtherNames` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OtherNames {
    syntax: SyntaxNode,
}

impl AstNode for OtherNames {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::OtherNames).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

/// A `OutsideName` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutsideName {
    syntax: SyntaxNode,
}

impl AstNode for OutsideName {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::OutsideName).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl OutsideName {
    /// The text, if present.
    #[must_use]
    pub fn text(&self) -> Option<StringLit> {
        support::child(&self.syntax, 0)
    }
}

/// A `Param` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Param {
    syntax: SyntaxNode,
}

impl AstNode for Param {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Param).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Param {
    /// The annotation, if present.
    #[must_use]
    pub fn annotation(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
    /// The default, if present.
    #[must_use]
    pub fn default(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The mutable, if present.
    #[must_use]
    pub fn mutable(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::MutKw)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The values from, if present.
    #[must_use]
    pub fn values_from(&self) -> Option<ValuesFrom> {
        support::child(&self.syntax, 0)
    }
}

/// A `ParamList` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParamList {
    syntax: SyntaxNode,
}

impl AstNode for ParamList {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ParamList).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ParamList {
    /// The params, if present.
    #[must_use]
    pub fn params(&self) -> Children<Param> {
        support::children(&self.syntax)
    }
    /// The self param, if present.
    #[must_use]
    pub fn self_param(&self) -> Option<SelfParam> {
        support::child(&self.syntax, 0)
    }
}

/// A `ParenExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParenExpr {
    syntax: SyntaxNode,
}

impl AstNode for ParenExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ParenExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ParenExpr {
    /// The inner, if present.
    #[must_use]
    pub fn inner(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `PathType` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PathType {
    syntax: SyntaxNode,
}

impl AstNode for PathType {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::PathType).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl PathType {
    /// The arguments, if present.
    #[must_use]
    pub fn arguments(&self) -> Option<TypeArgs> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<TypeName> {
        support::child(&self.syntax, 0)
    }
}

/// A `PatternList` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PatternList {
    syntax: SyntaxNode,
}

impl AstNode for PatternList {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::PatternList).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl PatternList {
    /// The patterns, if present.
    #[must_use]
    pub fn patterns(&self) -> Children<Pattern> {
        support::children(&self.syntax)
    }
}

/// A `PipeExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PipeExpr {
    syntax: SyntaxNode,
}

impl AstNode for PipeExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::PipeExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl PipeExpr {
    /// The function, if present.
    #[must_use]
    pub fn function(&self) -> Option<Expr> {
        support::child(&self.syntax, 1)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `QuestionExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct QuestionExpr {
    syntax: SyntaxNode,
}

impl AstNode for QuestionExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::QuestionExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl QuestionExpr {
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `RecordExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecordExpr {
    syntax: SyntaxNode,
}

impl AstNode for RecordExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::RecordExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl RecordExpr {
    /// The fields, if present.
    #[must_use]
    pub fn fields(&self) -> Option<RecordExprFields> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `RecordExprField` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecordExprField {
    syntax: SyntaxNode,
}

impl AstNode for RecordExprField {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::RecordExprField).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl RecordExprField {
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `RecordExprFields` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecordExprFields {
    syntax: SyntaxNode,
}

impl AstNode for RecordExprFields {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::RecordExprFields).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl RecordExprFields {
    /// The fields, if present.
    #[must_use]
    pub fn fields(&self) -> Children<RecordExprField> {
        support::children(&self.syntax)
    }
}

/// A `RecordPat` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecordPat {
    syntax: SyntaxNode,
}

impl AstNode for RecordPat {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::RecordPat).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl RecordPat {
    /// The fields, if present.
    #[must_use]
    pub fn fields(&self) -> Children<RecordPatField> {
        support::children(&self.syntax)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<TypeName> {
        support::child(&self.syntax, 0)
    }
    /// The rest, if present.
    #[must_use]
    pub fn rest(&self) -> Option<RestPat> {
        support::child(&self.syntax, 0)
    }
}

/// A `RecordPatField` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecordPatField {
    syntax: SyntaxNode,
}

impl AstNode for RecordPatField {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::RecordPatField).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl RecordPatField {
    /// The mutable, if present.
    #[must_use]
    pub fn mutable(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::MutKw)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The pattern, if present.
    #[must_use]
    pub fn pattern(&self) -> Option<Pattern> {
        support::child(&self.syntax, 0)
    }
}

/// A `RestExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RestExpr {
    syntax: SyntaxNode,
}

impl AstNode for RestExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::RestExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl RestExpr {
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `RestPat` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RestPat {
    syntax: SyntaxNode,
}

impl AstNode for RestPat {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::RestPat).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl RestPat {
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
}

/// A `ReturnClause` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReturnClause {
    syntax: SyntaxNode,
}

impl AstNode for ReturnClause {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ReturnClause).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ReturnClause {
    /// The assignment, if present.
    #[must_use]
    pub fn assignment(&self) -> Option<Assignment> {
        support::child(&self.syntax, 0)
    }
    /// The body, if present.
    #[must_use]
    pub fn body(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The pattern, if present.
    #[must_use]
    pub fn pattern(&self) -> Option<Pattern> {
        support::child(&self.syntax, 0)
    }
}

/// A `ReturnExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReturnExpr {
    syntax: SyntaxNode,
}

impl AstNode for ReturnExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ReturnExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ReturnExpr {
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `Row` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Row {
    syntax: SyntaxNode,
}

impl AstNode for Row {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Row).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Row {
    /// The effects, if present.
    #[must_use]
    pub fn effects(&self) -> Children<EffectRef> {
        support::children(&self.syntax)
    }
}

/// A `SelfBound` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SelfBound {
    syntax: SyntaxNode,
}

impl AstNode for SelfBound {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::SelfBound).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl SelfBound {
    /// The bounds, if present.
    #[must_use]
    pub fn bounds(&self) -> Children<Bound> {
        support::children(&self.syntax)
    }
    /// The of, if present.
    #[must_use]
    pub fn of(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
}

/// A `SelfParam` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SelfParam {
    syntax: SyntaxNode,
}

impl AstNode for SelfParam {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::SelfParam).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

/// A `SourceFile` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceFile {
    syntax: SyntaxNode,
}

impl AstNode for SourceFile {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::SourceFile).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl SourceFile {
    /// The imports, if present.
    #[must_use]
    pub fn imports(&self) -> Children<Import> {
        support::children(&self.syntax)
    }
    /// The items, if present.
    #[must_use]
    pub fn items(&self) -> Children<Item> {
        support::children(&self.syntax)
    }
}

/// A `StopExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StopExpr {
    syntax: SyntaxNode,
}

impl AstNode for StopExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::StopExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl StopExpr {
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `StringLit` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StringLit {
    syntax: SyntaxNode,
}

impl AstNode for StringLit {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::StringLit).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl StringLit {
    /// The interpolations, if present.
    #[must_use]
    pub fn interpolations(&self) -> Children<Interpolation> {
        support::children(&self.syntax)
    }
}

/// A `TemplateExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemplateExpr {
    syntax: SyntaxNode,
}

impl AstNode for TemplateExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::TemplateExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl TemplateExpr {
    /// The tag, if present.
    #[must_use]
    pub fn tag(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The text, if present.
    #[must_use]
    pub fn text(&self) -> Option<StringLit> {
        support::child(&self.syntax, 0)
    }
}

/// A `Test` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Test {
    syntax: SyntaxNode,
}

impl AstNode for Test {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Test).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Test {
    /// The body, if present.
    #[must_use]
    pub fn body(&self) -> Option<Block> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<StringLit> {
        support::child(&self.syntax, 0)
    }
}

/// A `TextPat` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextPat {
    syntax: SyntaxNode,
}

impl AstNode for TextPat {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::TextPat).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl TextPat {
    /// The tag, if present.
    #[must_use]
    pub fn tag(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The text, if present.
    #[must_use]
    pub fn text(&self) -> Option<StringLit> {
        support::child(&self.syntax, 0)
    }
}

/// A `Trait` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Trait {
    syntax: SyntaxNode,
}

impl AstNode for Trait {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Trait).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Trait {
    /// The bounds, if present.
    #[must_use]
    pub fn bounds(&self) -> Children<Bound> {
        support::children(&self.syntax)
    }
    /// The members, if present.
    #[must_use]
    pub fn members(&self) -> Option<MemberList> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
    /// The parts, if present.
    #[must_use]
    pub fn parts(&self) -> Option<TraitParts> {
        support::child(&self.syntax, 0)
    }
    /// The visibility, if present.
    #[must_use]
    pub fn visibility(&self) -> Option<Visibility> {
        support::child(&self.syntax, 0)
    }
}

/// A `TraitParts` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TraitParts {
    syntax: SyntaxNode,
}

impl AstNode for TraitParts {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::TraitParts).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl TraitParts {
    /// The names, if present.
    #[must_use]
    pub fn names(&self) -> Children<TypeName> {
        support::children(&self.syntax)
    }
}

/// A `TupleExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TupleExpr {
    syntax: SyntaxNode,
}

impl AstNode for TupleExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::TupleExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl TupleExpr {
    /// The elements, if present.
    #[must_use]
    pub fn elements(&self) -> Children<Expr> {
        support::children(&self.syntax)
    }
}

/// A `TuplePat` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TuplePat {
    syntax: SyntaxNode,
}

impl AstNode for TuplePat {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::TuplePat).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl TuplePat {
    /// The elements, if present.
    #[must_use]
    pub fn elements(&self) -> Children<Pattern> {
        support::children(&self.syntax)
    }
}

/// A `TupleType` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TupleType {
    syntax: SyntaxNode,
}

impl AstNode for TupleType {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::TupleType).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl TupleType {
    /// The elements, if present.
    #[must_use]
    pub fn elements(&self) -> Children<Type> {
        support::children(&self.syntax)
    }
}

/// A `TypeArgs` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypeArgs {
    syntax: SyntaxNode,
}

impl AstNode for TypeArgs {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::TypeArgs).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl TypeArgs {
    /// The types, if present.
    #[must_use]
    pub fn types(&self) -> Children<Type> {
        support::children(&self.syntax)
    }
}

/// A `TypeDecl` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypeDecl {
    syntax: SyntaxNode,
}

impl AstNode for TypeDecl {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::TypeDecl).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl TypeDecl {
    /// The alias, if present.
    #[must_use]
    pub fn alias(&self) -> Option<Type> {
        support::child(&self.syntax, 0)
    }
    /// The deriving, if present.
    #[must_use]
    pub fn deriving(&self) -> Option<DerivingClause> {
        support::child(&self.syntax, 0)
    }
    /// The fields, if present.
    #[must_use]
    pub fn fields(&self) -> Option<FieldList> {
        support::child(&self.syntax, 0)
    }
    /// The generics, if present.
    #[must_use]
    pub fn generics(&self) -> Option<GenericParams> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
    /// The opaque, if present.
    #[must_use]
    pub fn opaque(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::OpaqueKw)
    }
    /// The outside, if present.
    #[must_use]
    pub fn outside(&self) -> Option<OutsideName> {
        support::child(&self.syntax, 0)
    }
    /// The variants, if present.
    #[must_use]
    pub fn variants(&self) -> Children<Variant> {
        support::children(&self.syntax)
    }
    /// The visibility, if present.
    #[must_use]
    pub fn visibility(&self) -> Option<Visibility> {
        support::child(&self.syntax, 0)
    }
}

/// A `TypeName` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypeName {
    syntax: SyntaxNode,
}

impl AstNode for TypeName {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::TypeName).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl TypeName {
    /// The modules, if present.
    pub fn modules(&self) -> impl Iterator<Item = SyntaxToken> + use<> {
        support::tokens(&self.syntax, SyntaxKind::LowerIdent)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
}

/// A `UnaryExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnaryExpr {
    syntax: SyntaxNode,
}

impl AstNode for UnaryExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::UnaryExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl UnaryExpr {
    /// The operand, if present.
    #[must_use]
    pub fn operand(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// A `UpdateExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UpdateExpr {
    syntax: SyntaxNode,
}

impl AstNode for UpdateExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::UpdateExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl UpdateExpr {
    /// The base, if present.
    #[must_use]
    pub fn base(&self) -> Option<RestExpr> {
        support::child(&self.syntax, 0)
    }
    /// The fields, if present.
    #[must_use]
    pub fn fields(&self) -> Children<RecordExprField> {
        support::children(&self.syntax)
    }
}

/// A `ValuesFrom` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ValuesFrom {
    syntax: SyntaxNode,
}

impl AstNode for ValuesFrom {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::ValuesFrom).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl ValuesFrom {
    /// The of, if present.
    #[must_use]
    pub fn of(&self) -> Option<TypeName> {
        support::child(&self.syntax, 0)
    }
}

/// A `Variant` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Variant {
    syntax: SyntaxNode,
}

impl AstNode for Variant {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Variant).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl Variant {
    /// The fields, if present.
    #[must_use]
    pub fn fields(&self) -> Option<FieldList> {
        support::child(&self.syntax, 0)
    }
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        support::token(&self.syntax, SyntaxKind::UpperIdent)
    }
    /// The other names, if present.
    #[must_use]
    pub fn other_names(&self) -> Option<OtherNames> {
        support::child(&self.syntax, 0)
    }
    /// The outside, if present.
    #[must_use]
    pub fn outside(&self) -> Option<OutsideName> {
        support::child(&self.syntax, 0)
    }
    /// The payload, if present.
    #[must_use]
    pub fn payload(&self) -> Option<TupleType> {
        support::child(&self.syntax, 0)
    }
}

/// A `VariantPat` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VariantPat {
    syntax: SyntaxNode,
}

impl AstNode for VariantPat {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::VariantPat).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl VariantPat {
    /// The name, if present.
    #[must_use]
    pub fn name(&self) -> Option<TypeName> {
        support::child(&self.syntax, 0)
    }
    /// The payload, if present.
    #[must_use]
    pub fn payload(&self) -> Option<PatternList> {
        support::child(&self.syntax, 0)
    }
}

/// A `Visibility` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Visibility {
    syntax: SyntaxNode,
}

impl AstNode for Visibility {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::Visibility).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

/// A `WhileExpr` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WhileExpr {
    syntax: SyntaxNode,
}

impl AstNode for WhileExpr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::WhileExpr).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl WhileExpr {
    /// The body, if present.
    #[must_use]
    pub fn body(&self) -> Option<Block> {
        support::child_after(&self.syntax, 1, 0)
    }
    /// The condition, if present.
    #[must_use]
    pub fn condition(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
    /// The let condition, if present.
    #[must_use]
    pub fn let_condition(&self) -> Option<LetCondition> {
        support::child(&self.syntax, 0)
    }
}

/// A `WildcardPat` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WildcardPat {
    syntax: SyntaxNode,
}

impl AstNode for WildcardPat {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::WildcardPat).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

/// A `WithStmt` node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WithStmt {
    syntax: SyntaxNode,
}

impl AstNode for WithStmt {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        (syntax.kind() == SyntaxKind::WithStmt).then_some(Self { syntax })
    }

    fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
}

impl WithStmt {
    /// The params, if present.
    #[must_use]
    pub fn params(&self) -> Children<ClosureParam> {
        support::children(&self.syntax)
    }
    /// The value, if present.
    #[must_use]
    pub fn value(&self) -> Option<Expr> {
        support::child(&self.syntax, 0)
    }
}

/// One of several kinds of nodes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Expr {
    /// A `Literal` node.
    Literal(Literal),
    /// A `StringLit` node.
    StringLit(StringLit),
    /// A `TemplateExpr` node.
    TemplateExpr(TemplateExpr),
    /// A `NameExpr` node.
    NameExpr(NameExpr),
    /// A `ParenExpr` node.
    ParenExpr(ParenExpr),
    /// A `TupleExpr` node.
    TupleExpr(TupleExpr),
    /// A `ArrayExpr` node.
    ArrayExpr(ArrayExpr),
    /// A `RecordExpr` node.
    RecordExpr(RecordExpr),
    /// A `UpdateExpr` node.
    UpdateExpr(UpdateExpr),
    /// A `Block` node.
    Block(Block),
    /// A `IfExpr` node.
    IfExpr(IfExpr),
    /// A `MatchExpr` node.
    MatchExpr(MatchExpr),
    /// A `HandleExpr` node.
    HandleExpr(HandleExpr),
    /// A `ForExpr` node.
    ForExpr(ForExpr),
    /// A `WhileExpr` node.
    WhileExpr(WhileExpr),
    /// A `ClosureExpr` node.
    ClosureExpr(ClosureExpr),
    /// A `ReturnExpr` node.
    ReturnExpr(ReturnExpr),
    /// A `StopExpr` node.
    StopExpr(StopExpr),
    /// A `BreakExpr` node.
    BreakExpr(BreakExpr),
    /// A `ContinueExpr` node.
    ContinueExpr(ContinueExpr),
    /// A `PipeExpr` node.
    PipeExpr(PipeExpr),
    /// A `BinaryExpr` node.
    BinaryExpr(BinaryExpr),
    /// A `UnaryExpr` node.
    UnaryExpr(UnaryExpr),
    /// A `FieldExpr` node.
    FieldExpr(FieldExpr),
    /// A `NamedFieldExpr` node.
    NamedFieldExpr(NamedFieldExpr),
    /// A `CallExpr` node.
    CallExpr(CallExpr),
    /// A `IndexExpr` node.
    IndexExpr(IndexExpr),
    /// A `QuestionExpr` node.
    QuestionExpr(QuestionExpr),
}

impl AstNode for Expr {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        None
            .or_else(|| Literal::cast(syntax.clone()).map(Self::Literal))
            .or_else(|| StringLit::cast(syntax.clone()).map(Self::StringLit))
            .or_else(|| TemplateExpr::cast(syntax.clone()).map(Self::TemplateExpr))
            .or_else(|| NameExpr::cast(syntax.clone()).map(Self::NameExpr))
            .or_else(|| ParenExpr::cast(syntax.clone()).map(Self::ParenExpr))
            .or_else(|| TupleExpr::cast(syntax.clone()).map(Self::TupleExpr))
            .or_else(|| ArrayExpr::cast(syntax.clone()).map(Self::ArrayExpr))
            .or_else(|| RecordExpr::cast(syntax.clone()).map(Self::RecordExpr))
            .or_else(|| UpdateExpr::cast(syntax.clone()).map(Self::UpdateExpr))
            .or_else(|| Block::cast(syntax.clone()).map(Self::Block))
            .or_else(|| IfExpr::cast(syntax.clone()).map(Self::IfExpr))
            .or_else(|| MatchExpr::cast(syntax.clone()).map(Self::MatchExpr))
            .or_else(|| HandleExpr::cast(syntax.clone()).map(Self::HandleExpr))
            .or_else(|| ForExpr::cast(syntax.clone()).map(Self::ForExpr))
            .or_else(|| WhileExpr::cast(syntax.clone()).map(Self::WhileExpr))
            .or_else(|| ClosureExpr::cast(syntax.clone()).map(Self::ClosureExpr))
            .or_else(|| ReturnExpr::cast(syntax.clone()).map(Self::ReturnExpr))
            .or_else(|| StopExpr::cast(syntax.clone()).map(Self::StopExpr))
            .or_else(|| BreakExpr::cast(syntax.clone()).map(Self::BreakExpr))
            .or_else(|| ContinueExpr::cast(syntax.clone()).map(Self::ContinueExpr))
            .or_else(|| PipeExpr::cast(syntax.clone()).map(Self::PipeExpr))
            .or_else(|| BinaryExpr::cast(syntax.clone()).map(Self::BinaryExpr))
            .or_else(|| UnaryExpr::cast(syntax.clone()).map(Self::UnaryExpr))
            .or_else(|| FieldExpr::cast(syntax.clone()).map(Self::FieldExpr))
            .or_else(|| NamedFieldExpr::cast(syntax.clone()).map(Self::NamedFieldExpr))
            .or_else(|| CallExpr::cast(syntax.clone()).map(Self::CallExpr))
            .or_else(|| IndexExpr::cast(syntax.clone()).map(Self::IndexExpr))
            .or_else(|| QuestionExpr::cast(syntax.clone()).map(Self::QuestionExpr))
    }

    fn syntax(&self) -> &SyntaxNode {
        match self {
            Self::Literal(node) => node.syntax(),
            Self::StringLit(node) => node.syntax(),
            Self::TemplateExpr(node) => node.syntax(),
            Self::NameExpr(node) => node.syntax(),
            Self::ParenExpr(node) => node.syntax(),
            Self::TupleExpr(node) => node.syntax(),
            Self::ArrayExpr(node) => node.syntax(),
            Self::RecordExpr(node) => node.syntax(),
            Self::UpdateExpr(node) => node.syntax(),
            Self::Block(node) => node.syntax(),
            Self::IfExpr(node) => node.syntax(),
            Self::MatchExpr(node) => node.syntax(),
            Self::HandleExpr(node) => node.syntax(),
            Self::ForExpr(node) => node.syntax(),
            Self::WhileExpr(node) => node.syntax(),
            Self::ClosureExpr(node) => node.syntax(),
            Self::ReturnExpr(node) => node.syntax(),
            Self::StopExpr(node) => node.syntax(),
            Self::BreakExpr(node) => node.syntax(),
            Self::ContinueExpr(node) => node.syntax(),
            Self::PipeExpr(node) => node.syntax(),
            Self::BinaryExpr(node) => node.syntax(),
            Self::UnaryExpr(node) => node.syntax(),
            Self::FieldExpr(node) => node.syntax(),
            Self::NamedFieldExpr(node) => node.syntax(),
            Self::CallExpr(node) => node.syntax(),
            Self::IndexExpr(node) => node.syntax(),
            Self::QuestionExpr(node) => node.syntax(),
        }
    }
}

/// One of several kinds of nodes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Item {
    /// A `Fn` node.
    Fn(Fn),
    /// A `TypeDecl` node.
    TypeDecl(TypeDecl),
    /// A `Trait` node.
    Trait(Trait),
    /// A `Impl` node.
    Impl(Impl),
    /// A `Effect` node.
    Effect(Effect),
    /// A `Extern` node.
    Extern(Extern),
    /// A `BuiltInType` node.
    BuiltInType(BuiltInType),
    /// A `Const` node.
    Const(Const),
    /// A `Test` node.
    Test(Test),
}

impl AstNode for Item {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        None
            .or_else(|| Fn::cast(syntax.clone()).map(Self::Fn))
            .or_else(|| TypeDecl::cast(syntax.clone()).map(Self::TypeDecl))
            .or_else(|| Trait::cast(syntax.clone()).map(Self::Trait))
            .or_else(|| Impl::cast(syntax.clone()).map(Self::Impl))
            .or_else(|| Effect::cast(syntax.clone()).map(Self::Effect))
            .or_else(|| Extern::cast(syntax.clone()).map(Self::Extern))
            .or_else(|| BuiltInType::cast(syntax.clone()).map(Self::BuiltInType))
            .or_else(|| Const::cast(syntax.clone()).map(Self::Const))
            .or_else(|| Test::cast(syntax.clone()).map(Self::Test))
    }

    fn syntax(&self) -> &SyntaxNode {
        match self {
            Self::Fn(node) => node.syntax(),
            Self::TypeDecl(node) => node.syntax(),
            Self::Trait(node) => node.syntax(),
            Self::Impl(node) => node.syntax(),
            Self::Effect(node) => node.syntax(),
            Self::Extern(node) => node.syntax(),
            Self::BuiltInType(node) => node.syntax(),
            Self::Const(node) => node.syntax(),
            Self::Test(node) => node.syntax(),
        }
    }
}

/// One of several kinds of nodes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Pattern {
    /// A `OrPat` node.
    OrPat(OrPat),
    /// A `WildcardPat` node.
    WildcardPat(WildcardPat),
    /// A `LiteralPat` node.
    LiteralPat(LiteralPat),
    /// A `TextPat` node.
    TextPat(TextPat),
    /// A `BindPat` node.
    BindPat(BindPat),
    /// A `VariantPat` node.
    VariantPat(VariantPat),
    /// A `RecordPat` node.
    RecordPat(RecordPat),
    /// A `TuplePat` node.
    TuplePat(TuplePat),
    /// A `ListPat` node.
    ListPat(ListPat),
}

impl AstNode for Pattern {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        None
            .or_else(|| OrPat::cast(syntax.clone()).map(Self::OrPat))
            .or_else(|| WildcardPat::cast(syntax.clone()).map(Self::WildcardPat))
            .or_else(|| LiteralPat::cast(syntax.clone()).map(Self::LiteralPat))
            .or_else(|| TextPat::cast(syntax.clone()).map(Self::TextPat))
            .or_else(|| BindPat::cast(syntax.clone()).map(Self::BindPat))
            .or_else(|| VariantPat::cast(syntax.clone()).map(Self::VariantPat))
            .or_else(|| RecordPat::cast(syntax.clone()).map(Self::RecordPat))
            .or_else(|| TuplePat::cast(syntax.clone()).map(Self::TuplePat))
            .or_else(|| ListPat::cast(syntax.clone()).map(Self::ListPat))
    }

    fn syntax(&self) -> &SyntaxNode {
        match self {
            Self::OrPat(node) => node.syntax(),
            Self::WildcardPat(node) => node.syntax(),
            Self::LiteralPat(node) => node.syntax(),
            Self::TextPat(node) => node.syntax(),
            Self::BindPat(node) => node.syntax(),
            Self::VariantPat(node) => node.syntax(),
            Self::RecordPat(node) => node.syntax(),
            Self::TuplePat(node) => node.syntax(),
            Self::ListPat(node) => node.syntax(),
        }
    }
}

/// One of several kinds of nodes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Statement {
    /// A `LetStmt` node.
    LetStmt(LetStmt),
    /// A `DeferStmt` node.
    DeferStmt(DeferStmt),
    /// A `WithStmt` node.
    WithStmt(WithStmt),
    /// A `Assignment` node.
    Assignment(Assignment),
    /// A `ExprStmt` node.
    ExprStmt(ExprStmt),
}

impl AstNode for Statement {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        None
            .or_else(|| LetStmt::cast(syntax.clone()).map(Self::LetStmt))
            .or_else(|| DeferStmt::cast(syntax.clone()).map(Self::DeferStmt))
            .or_else(|| WithStmt::cast(syntax.clone()).map(Self::WithStmt))
            .or_else(|| Assignment::cast(syntax.clone()).map(Self::Assignment))
            .or_else(|| ExprStmt::cast(syntax.clone()).map(Self::ExprStmt))
    }

    fn syntax(&self) -> &SyntaxNode {
        match self {
            Self::LetStmt(node) => node.syntax(),
            Self::DeferStmt(node) => node.syntax(),
            Self::WithStmt(node) => node.syntax(),
            Self::Assignment(node) => node.syntax(),
            Self::ExprStmt(node) => node.syntax(),
        }
    }
}

/// One of several kinds of nodes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    /// A `ModeType` node.
    ModeType(ModeType),
    /// A `PathType` node.
    PathType(PathType),
    /// A `TupleType` node.
    TupleType(TupleType),
    /// A `FnType` node.
    FnType(FnType),
}

impl AstNode for Type {
    fn cast(syntax: SyntaxNode) -> Option<Self> {
        None
            .or_else(|| ModeType::cast(syntax.clone()).map(Self::ModeType))
            .or_else(|| PathType::cast(syntax.clone()).map(Self::PathType))
            .or_else(|| TupleType::cast(syntax.clone()).map(Self::TupleType))
            .or_else(|| FnType::cast(syntax.clone()).map(Self::FnType))
    }

    fn syntax(&self) -> &SyntaxNode {
        match self {
            Self::ModeType(node) => node.syntax(),
            Self::PathType(node) => node.syntax(),
            Self::TupleType(node) => node.syntax(),
            Self::FnType(node) => node.syntax(),
        }
    }
}
