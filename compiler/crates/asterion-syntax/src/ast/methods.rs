//! Convenience methods on generated AST enums.

use super::{
    AstNode, BuiltInType, DerivedSetting, DerivedTrait, GenericParams, Item, Visibility, support,
};
use crate::{SyntaxKind, SyntaxToken};

impl Item {
    /// The visibility modifier on this declaration, if it has one.
    #[must_use]
    pub fn visibility(&self) -> Option<Visibility> {
        match self {
            Self::Fn(item) => item.visibility(),
            Self::TypeDecl(item) => item.visibility(),
            Self::Trait(item) => item.visibility(),
            Self::Effect(item) => item.visibility(),
            Self::Const(item) => item.visibility(),
            Self::BuiltInType(item) => item.visibility(),
            Self::Impl(_) | Self::Extern(_) | Self::Test(_) => None,
        }
    }

    /// The type parameters of this declaration, if it has any.
    #[must_use]
    pub fn generics(&self) -> Option<GenericParams> {
        match self {
            Self::Fn(item) => item.generics(),
            Self::TypeDecl(item) => item.generics(),
            Self::Effect(item) => item.generics(),
            Self::Impl(item) => item.generics(),
            Self::BuiltInType(item) => item.generics(),
            Self::Trait(_) | Self::Extern(_) | Self::Const(_) | Self::Test(_) => None,
        }
    }
}

impl BuiltInType {
    /// Its name, which is in small letters for a type of numbers.
    #[must_use]
    pub fn name(&self) -> Option<SyntaxToken> {
        self.upper().or_else(|| self.lower())
    }
}

impl DerivedTrait {
    /// The names in `( )` after the derived name, as the operations in `Remote(list, stats)`.
    pub fn names(&self) -> impl Iterator<Item = SyntaxToken> + use<> {
        support::tokens(self.syntax(), SyntaxKind::LowerIdent)
    }

    /// What stands after `label:` in the `( )`, as in `Codec(tag: "kind", names: "camelCase")`.
    #[must_use]
    pub fn setting(&self, label: &str) -> Option<DerivedSetting> {
        let is_it = |setting: &DerivedSetting| {
            let found = setting.label();
            found.is_some_and(|found| found.text() == label)
        };
        self.settings().find(is_it)
    }
}
