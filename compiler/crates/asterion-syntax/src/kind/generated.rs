// Generated from `syntax.toml` by `cargo xtask codegen`. Do not edit.

/// What a token or node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u16)]
pub enum SyntaxKind {
    /// a comment
    BlockComment,
    /// a byte order mark
    ByteOrderMark,
    /// a character
    Char,
    /// a doc comment
    DocComment,
    /// the end of the file
    EndOfFile,
    /// a number
    Float,
    /// a number
    Integer,
    /// `}`
    InterpolationEnd,
    /// `${`
    InterpolationStart,
    /// a comment
    LineComment,
    /// a lowercase name
    LowerIdent,
    /// a string
    Quote,
    /// a string
    RawQuote,
    /// text
    StringText,
    /// an unknown character
    Unknown,
    /// an uppercase name
    UpperIdent,
    /// whitespace
    Whitespace,
    /// `&&`
    AmpAmp,
    /// `->`
    Arrow,
    /// `@`
    At,
    /// `!`
    Bang,
    /// `!=`
    BangEq,
    /// `:`
    Colon,
    /// `,`
    Comma,
    /// `.`
    Dot,
    /// `..`
    DotDot,
    /// `..=`
    DotDotEq,
    /// `=`
    Eq,
    /// `==`
    EqEq,
    /// `=>`
    FatArrow,
    /// `>`
    Gt,
    /// `>=`
    GtEq,
    /// `{`
    LBrace,
    /// `[`
    LBracket,
    /// `(`
    LParen,
    /// `<`
    Lt,
    /// `<=`
    LtEq,
    /// `-`
    Minus,
    /// `-=`
    MinusEq,
    /// `%`
    Percent,
    /// `%=`
    PercentEq,
    /// `|`
    Pipe,
    /// `|>`
    PipeGt,
    /// `||`
    PipePipe,
    /// `+`
    Plus,
    /// `+=`
    PlusEq,
    /// `?`
    Question,
    /// `}`
    RBrace,
    /// `]`
    RBracket,
    /// `)`
    RParen,
    /// `;`
    Semicolon,
    /// `/`
    Slash,
    /// `/=`
    SlashEq,
    /// `*`
    Star,
    /// `*=`
    StarEq,
    /// `_`
    Underscore,
    /// `Self`
    SelfTypeKw,
    /// `break`
    BreakKw,
    /// `continue`
    ContinueKw,
    /// `defer`
    DeferKw,
    /// `deriving`
    DerivingKw,
    /// `does`
    DoesKw,
    /// `else`
    ElseKw,
    /// `false`
    FalseKw,
    /// `fn`
    FnKw,
    /// `for`
    ForKw,
    /// `if`
    IfKw,
    /// `in`
    InKw,
    /// `let`
    LetKw,
    /// `match`
    MatchKw,
    /// `mut`
    MutKw,
    /// `return`
    ReturnKw,
    /// `self`
    SelfKw,
    /// `true`
    TrueKw,
    /// `while`
    WhileKw,
    /// `with`
    WithKw,
    /// `effect`
    EffectKw,
    /// `extern`
    ExternKw,
    /// `handle`
    HandleKw,
    /// `impl`
    ImplKw,
    /// `import`
    ImportKw,
    /// `kept`
    KeptKw,
    /// `local`
    LocalKw,
    /// `once`
    OnceKw,
    /// `opaque`
    OpaqueKw,
    /// `pub`
    PubKw,
    /// `resume`
    ResumeKw,
    /// `stop`
    StopKw,
    /// `test`
    TestKw,
    /// `trait`
    TraitKw,
    /// `type`
    TypeKw,
    /// `unique`
    UniqueKw,
    /// A node.
    Arg,
    /// A node.
    ArgList,
    /// A node.
    ArrayExpr,
    /// A node.
    Assignment,
    /// A node.
    AssocBinding,
    /// A node.
    AssocType,
    /// A node.
    BinaryExpr,
    /// A node.
    BindPat,
    /// A node.
    Block,
    /// A node.
    BlockArg,
    /// A node.
    Bound,
    /// A node.
    BreakExpr,
    /// A node.
    BuiltInType,
    /// A node.
    CallExpr,
    /// A node.
    Clause,
    /// A node.
    ClauseList,
    /// A node.
    ClosureExpr,
    /// A node.
    ClosureParam,
    /// A node.
    ClosureParamList,
    /// A node.
    Const,
    /// A node.
    ContinueExpr,
    /// A node.
    DeferStmt,
    /// A node.
    DerivedSetting,
    /// A node.
    DerivedTrait,
    /// A node.
    DerivingClause,
    /// A node.
    Effect,
    /// A node.
    EffectRef,
    /// A node.
    Error,
    /// A node.
    ExprStmt,
    /// A node.
    Extern,
    /// A node.
    Field,
    /// A node.
    FieldExpr,
    /// A node.
    FieldList,
    /// A node.
    Fn,
    /// A node.
    FnType,
    /// A node.
    ForExpr,
    /// A node.
    GenericParam,
    /// A node.
    GenericParams,
    /// A node.
    Guard,
    /// A node.
    HandleExpr,
    /// A node.
    IfExpr,
    /// A node.
    Impl,
    /// A node.
    Import,
    /// A node.
    ImportList,
    /// A node.
    ImportName,
    /// A node.
    IndexExpr,
    /// A node.
    Interpolation,
    /// A node.
    LetCondition,
    /// A node.
    LetElse,
    /// A node.
    LetStmt,
    /// A node.
    ListPat,
    /// A node.
    Literal,
    /// A node.
    LiteralPat,
    /// A node.
    MatchArm,
    /// A node.
    MatchArmList,
    /// A node.
    MatchExpr,
    /// A node.
    MemberList,
    /// A node.
    ModeType,
    /// A node.
    NameExpr,
    /// A node.
    NamedFieldExpr,
    /// A node.
    OrPat,
    /// A node.
    OtherNames,
    /// A node.
    OutsideName,
    /// A node.
    Param,
    /// A node.
    ParamList,
    /// A node.
    ParenExpr,
    /// A node.
    PathType,
    /// A node.
    PatternList,
    /// A node.
    PipeExpr,
    /// A node.
    QuestionExpr,
    /// A node.
    RecordExpr,
    /// A node.
    RecordExprField,
    /// A node.
    RecordExprFields,
    /// A node.
    RecordPat,
    /// A node.
    RecordPatField,
    /// A node.
    RestExpr,
    /// A node.
    RestPat,
    /// A node.
    ReturnClause,
    /// A node.
    ReturnExpr,
    /// A node.
    Row,
    /// A node.
    SelfBound,
    /// A node.
    SelfParam,
    /// A node.
    SourceFile,
    /// A node.
    StopExpr,
    /// A node.
    StringLit,
    /// A node.
    TemplateExpr,
    /// A node.
    Test,
    /// A node.
    TextPat,
    /// A node.
    Trait,
    /// A node.
    TraitParts,
    /// A node.
    TupleExpr,
    /// A node.
    TuplePat,
    /// A node.
    TupleType,
    /// A node.
    TypeArgs,
    /// A node.
    TypeDecl,
    /// A node.
    TypeName,
    /// A node.
    UnaryExpr,
    /// A node.
    UpdateExpr,
    /// A node.
    ValuesFrom,
    /// A node.
    Variant,
    /// A node.
    VariantPat,
    /// A node.
    Visibility,
    /// A node.
    WhileExpr,
    /// A node.
    WildcardPat,
    /// A node.
    WithStmt,
}

/// All kinds in order, with the words that describe them.
pub(crate) const KINDS: &[(SyntaxKind, &str)] = &[
    (SyntaxKind::BlockComment, "a comment"),
    (SyntaxKind::ByteOrderMark, "a byte order mark"),
    (SyntaxKind::Char, "a character"),
    (SyntaxKind::DocComment, "a doc comment"),
    (SyntaxKind::EndOfFile, "the end of the file"),
    (SyntaxKind::Float, "a number"),
    (SyntaxKind::Integer, "a number"),
    (SyntaxKind::InterpolationEnd, "`}`"),
    (SyntaxKind::InterpolationStart, "`${`"),
    (SyntaxKind::LineComment, "a comment"),
    (SyntaxKind::LowerIdent, "a lowercase name"),
    (SyntaxKind::Quote, "a string"),
    (SyntaxKind::RawQuote, "a string"),
    (SyntaxKind::StringText, "text"),
    (SyntaxKind::Unknown, "an unknown character"),
    (SyntaxKind::UpperIdent, "an uppercase name"),
    (SyntaxKind::Whitespace, "whitespace"),
    (SyntaxKind::AmpAmp, "`&&`"),
    (SyntaxKind::Arrow, "`->`"),
    (SyntaxKind::At, "`@`"),
    (SyntaxKind::Bang, "`!`"),
    (SyntaxKind::BangEq, "`!=`"),
    (SyntaxKind::Colon, "`:`"),
    (SyntaxKind::Comma, "`,`"),
    (SyntaxKind::Dot, "`.`"),
    (SyntaxKind::DotDot, "`..`"),
    (SyntaxKind::DotDotEq, "`..=`"),
    (SyntaxKind::Eq, "`=`"),
    (SyntaxKind::EqEq, "`==`"),
    (SyntaxKind::FatArrow, "`=>`"),
    (SyntaxKind::Gt, "`>`"),
    (SyntaxKind::GtEq, "`>=`"),
    (SyntaxKind::LBrace, "`{`"),
    (SyntaxKind::LBracket, "`[`"),
    (SyntaxKind::LParen, "`(`"),
    (SyntaxKind::Lt, "`<`"),
    (SyntaxKind::LtEq, "`<=`"),
    (SyntaxKind::Minus, "`-`"),
    (SyntaxKind::MinusEq, "`-=`"),
    (SyntaxKind::Percent, "`%`"),
    (SyntaxKind::PercentEq, "`%=`"),
    (SyntaxKind::Pipe, "`|`"),
    (SyntaxKind::PipeGt, "`|>`"),
    (SyntaxKind::PipePipe, "`||`"),
    (SyntaxKind::Plus, "`+`"),
    (SyntaxKind::PlusEq, "`+=`"),
    (SyntaxKind::Question, "`?`"),
    (SyntaxKind::RBrace, "`}`"),
    (SyntaxKind::RBracket, "`]`"),
    (SyntaxKind::RParen, "`)`"),
    (SyntaxKind::Semicolon, "`;`"),
    (SyntaxKind::Slash, "`/`"),
    (SyntaxKind::SlashEq, "`/=`"),
    (SyntaxKind::Star, "`*`"),
    (SyntaxKind::StarEq, "`*=`"),
    (SyntaxKind::Underscore, "`_`"),
    (SyntaxKind::SelfTypeKw, "`Self`"),
    (SyntaxKind::BreakKw, "`break`"),
    (SyntaxKind::ContinueKw, "`continue`"),
    (SyntaxKind::DeferKw, "`defer`"),
    (SyntaxKind::DerivingKw, "`deriving`"),
    (SyntaxKind::DoesKw, "`does`"),
    (SyntaxKind::ElseKw, "`else`"),
    (SyntaxKind::FalseKw, "`false`"),
    (SyntaxKind::FnKw, "`fn`"),
    (SyntaxKind::ForKw, "`for`"),
    (SyntaxKind::IfKw, "`if`"),
    (SyntaxKind::InKw, "`in`"),
    (SyntaxKind::LetKw, "`let`"),
    (SyntaxKind::MatchKw, "`match`"),
    (SyntaxKind::MutKw, "`mut`"),
    (SyntaxKind::ReturnKw, "`return`"),
    (SyntaxKind::SelfKw, "`self`"),
    (SyntaxKind::TrueKw, "`true`"),
    (SyntaxKind::WhileKw, "`while`"),
    (SyntaxKind::WithKw, "`with`"),
    (SyntaxKind::EffectKw, "`effect`"),
    (SyntaxKind::ExternKw, "`extern`"),
    (SyntaxKind::HandleKw, "`handle`"),
    (SyntaxKind::ImplKw, "`impl`"),
    (SyntaxKind::ImportKw, "`import`"),
    (SyntaxKind::KeptKw, "`kept`"),
    (SyntaxKind::LocalKw, "`local`"),
    (SyntaxKind::OnceKw, "`once`"),
    (SyntaxKind::OpaqueKw, "`opaque`"),
    (SyntaxKind::PubKw, "`pub`"),
    (SyntaxKind::ResumeKw, "`resume`"),
    (SyntaxKind::StopKw, "`stop`"),
    (SyntaxKind::TestKw, "`test`"),
    (SyntaxKind::TraitKw, "`trait`"),
    (SyntaxKind::TypeKw, "`type`"),
    (SyntaxKind::UniqueKw, "`unique`"),
    (SyntaxKind::Arg, "code"),
    (SyntaxKind::ArgList, "code"),
    (SyntaxKind::ArrayExpr, "code"),
    (SyntaxKind::Assignment, "code"),
    (SyntaxKind::AssocBinding, "code"),
    (SyntaxKind::AssocType, "code"),
    (SyntaxKind::BinaryExpr, "code"),
    (SyntaxKind::BindPat, "code"),
    (SyntaxKind::Block, "code"),
    (SyntaxKind::BlockArg, "code"),
    (SyntaxKind::Bound, "code"),
    (SyntaxKind::BreakExpr, "code"),
    (SyntaxKind::BuiltInType, "code"),
    (SyntaxKind::CallExpr, "code"),
    (SyntaxKind::Clause, "code"),
    (SyntaxKind::ClauseList, "code"),
    (SyntaxKind::ClosureExpr, "code"),
    (SyntaxKind::ClosureParam, "code"),
    (SyntaxKind::ClosureParamList, "code"),
    (SyntaxKind::Const, "code"),
    (SyntaxKind::ContinueExpr, "code"),
    (SyntaxKind::DeferStmt, "code"),
    (SyntaxKind::DerivedSetting, "code"),
    (SyntaxKind::DerivedTrait, "code"),
    (SyntaxKind::DerivingClause, "code"),
    (SyntaxKind::Effect, "code"),
    (SyntaxKind::EffectRef, "code"),
    (SyntaxKind::Error, "code"),
    (SyntaxKind::ExprStmt, "code"),
    (SyntaxKind::Extern, "code"),
    (SyntaxKind::Field, "code"),
    (SyntaxKind::FieldExpr, "code"),
    (SyntaxKind::FieldList, "code"),
    (SyntaxKind::Fn, "code"),
    (SyntaxKind::FnType, "code"),
    (SyntaxKind::ForExpr, "code"),
    (SyntaxKind::GenericParam, "code"),
    (SyntaxKind::GenericParams, "code"),
    (SyntaxKind::Guard, "code"),
    (SyntaxKind::HandleExpr, "code"),
    (SyntaxKind::IfExpr, "code"),
    (SyntaxKind::Impl, "code"),
    (SyntaxKind::Import, "code"),
    (SyntaxKind::ImportList, "code"),
    (SyntaxKind::ImportName, "code"),
    (SyntaxKind::IndexExpr, "code"),
    (SyntaxKind::Interpolation, "code"),
    (SyntaxKind::LetCondition, "code"),
    (SyntaxKind::LetElse, "code"),
    (SyntaxKind::LetStmt, "code"),
    (SyntaxKind::ListPat, "code"),
    (SyntaxKind::Literal, "code"),
    (SyntaxKind::LiteralPat, "code"),
    (SyntaxKind::MatchArm, "code"),
    (SyntaxKind::MatchArmList, "code"),
    (SyntaxKind::MatchExpr, "code"),
    (SyntaxKind::MemberList, "code"),
    (SyntaxKind::ModeType, "code"),
    (SyntaxKind::NameExpr, "code"),
    (SyntaxKind::NamedFieldExpr, "code"),
    (SyntaxKind::OrPat, "code"),
    (SyntaxKind::OtherNames, "code"),
    (SyntaxKind::OutsideName, "code"),
    (SyntaxKind::Param, "code"),
    (SyntaxKind::ParamList, "code"),
    (SyntaxKind::ParenExpr, "code"),
    (SyntaxKind::PathType, "code"),
    (SyntaxKind::PatternList, "code"),
    (SyntaxKind::PipeExpr, "code"),
    (SyntaxKind::QuestionExpr, "code"),
    (SyntaxKind::RecordExpr, "code"),
    (SyntaxKind::RecordExprField, "code"),
    (SyntaxKind::RecordExprFields, "code"),
    (SyntaxKind::RecordPat, "code"),
    (SyntaxKind::RecordPatField, "code"),
    (SyntaxKind::RestExpr, "code"),
    (SyntaxKind::RestPat, "code"),
    (SyntaxKind::ReturnClause, "code"),
    (SyntaxKind::ReturnExpr, "code"),
    (SyntaxKind::Row, "code"),
    (SyntaxKind::SelfBound, "code"),
    (SyntaxKind::SelfParam, "code"),
    (SyntaxKind::SourceFile, "code"),
    (SyntaxKind::StopExpr, "code"),
    (SyntaxKind::StringLit, "code"),
    (SyntaxKind::TemplateExpr, "code"),
    (SyntaxKind::Test, "code"),
    (SyntaxKind::TextPat, "code"),
    (SyntaxKind::Trait, "code"),
    (SyntaxKind::TraitParts, "code"),
    (SyntaxKind::TupleExpr, "code"),
    (SyntaxKind::TuplePat, "code"),
    (SyntaxKind::TupleType, "code"),
    (SyntaxKind::TypeArgs, "code"),
    (SyntaxKind::TypeDecl, "code"),
    (SyntaxKind::TypeName, "code"),
    (SyntaxKind::UnaryExpr, "code"),
    (SyntaxKind::UpdateExpr, "code"),
    (SyntaxKind::ValuesFrom, "code"),
    (SyntaxKind::Variant, "code"),
    (SyntaxKind::VariantPat, "code"),
    (SyntaxKind::Visibility, "code"),
    (SyntaxKind::WhileExpr, "code"),
    (SyntaxKind::WildcardPat, "code"),
    (SyntaxKind::WithStmt, "code"),
];

/// Reserved words, sorted by text.
pub(crate) const KEYWORDS: &[(&str, SyntaxKind)] = &[
    ("Self", SyntaxKind::SelfTypeKw),
    ("break", SyntaxKind::BreakKw),
    ("continue", SyntaxKind::ContinueKw),
    ("defer", SyntaxKind::DeferKw),
    ("deriving", SyntaxKind::DerivingKw),
    ("does", SyntaxKind::DoesKw),
    ("else", SyntaxKind::ElseKw),
    ("false", SyntaxKind::FalseKw),
    ("fn", SyntaxKind::FnKw),
    ("for", SyntaxKind::ForKw),
    ("if", SyntaxKind::IfKw),
    ("in", SyntaxKind::InKw),
    ("let", SyntaxKind::LetKw),
    ("match", SyntaxKind::MatchKw),
    ("mut", SyntaxKind::MutKw),
    ("return", SyntaxKind::ReturnKw),
    ("self", SyntaxKind::SelfKw),
    ("true", SyntaxKind::TrueKw),
    ("while", SyntaxKind::WhileKw),
    ("with", SyntaxKind::WithKw),
];

/// Words that are keywords only at certain places, sorted by text.
pub(crate) const WORDS: &[(&str, SyntaxKind)] = &[
    ("effect", SyntaxKind::EffectKw),
    ("extern", SyntaxKind::ExternKw),
    ("handle", SyntaxKind::HandleKw),
    ("impl", SyntaxKind::ImplKw),
    ("import", SyntaxKind::ImportKw),
    ("kept", SyntaxKind::KeptKw),
    ("local", SyntaxKind::LocalKw),
    ("once", SyntaxKind::OnceKw),
    ("opaque", SyntaxKind::OpaqueKw),
    ("pub", SyntaxKind::PubKw),
    ("resume", SyntaxKind::ResumeKw),
    ("stop", SyntaxKind::StopKw),
    ("test", SyntaxKind::TestKw),
    ("trait", SyntaxKind::TraitKw),
    ("type", SyntaxKind::TypeKw),
    ("unique", SyntaxKind::UniqueKw),
];

/// Punctuation, with longer tokens before their beginnings.
pub(crate) const PUNCTUATION: &[(&str, SyntaxKind)] = &[
    ("..=", SyntaxKind::DotDotEq),
    ("&&", SyntaxKind::AmpAmp),
    ("->", SyntaxKind::Arrow),
    ("!=", SyntaxKind::BangEq),
    ("..", SyntaxKind::DotDot),
    ("==", SyntaxKind::EqEq),
    ("=>", SyntaxKind::FatArrow),
    (">=", SyntaxKind::GtEq),
    ("<=", SyntaxKind::LtEq),
    ("-=", SyntaxKind::MinusEq),
    ("%=", SyntaxKind::PercentEq),
    ("|>", SyntaxKind::PipeGt),
    ("||", SyntaxKind::PipePipe),
    ("+=", SyntaxKind::PlusEq),
    ("/=", SyntaxKind::SlashEq),
    ("*=", SyntaxKind::StarEq),
    ("@", SyntaxKind::At),
    ("!", SyntaxKind::Bang),
    (":", SyntaxKind::Colon),
    (",", SyntaxKind::Comma),
    (".", SyntaxKind::Dot),
    ("=", SyntaxKind::Eq),
    (">", SyntaxKind::Gt),
    ("{", SyntaxKind::LBrace),
    ("[", SyntaxKind::LBracket),
    ("(", SyntaxKind::LParen),
    ("<", SyntaxKind::Lt),
    ("-", SyntaxKind::Minus),
    ("%", SyntaxKind::Percent),
    ("|", SyntaxKind::Pipe),
    ("+", SyntaxKind::Plus),
    ("?", SyntaxKind::Question),
    ("}", SyntaxKind::RBrace),
    ("]", SyntaxKind::RBracket),
    (")", SyntaxKind::RParen),
    (";", SyntaxKind::Semicolon),
    ("/", SyntaxKind::Slash),
    ("*", SyntaxKind::Star),
    ("_", SyntaxKind::Underscore),
];
