//! `deriving` after a type (section 2).

use asterion_spec::SpecRule;

use super::{atoms, types};
use crate::SyntaxKind;
use crate::kind::TokenSet;
use crate::parser::Parser;

/// What a derived trait of a type can have to know (TYP-39).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    /// `tag: "kind"` (TYP-102)
    Tag,
    /// `names: "camelCase"` (TYP-67)
    Names,
    /// `unknown: Ignored` (TYP-103)
    Unknown,
}

impl Setting {
    const ALL: [Self; 3] = [Self::Tag, Self::Names, Self::Unknown];

    fn label(self) -> &'static str {
        match self {
            Self::Tag => "tag",
            Self::Names => "names",
            Self::Unknown => "unknown",
        }
    }

    /// How it is written.
    fn example(self) -> &'static str {
        match self {
            Self::Tag => "tag: \"type\"",
            Self::Names => "names: \"camelCase\"",
            Self::Unknown => "unknown: Ignored",
        }
    }

    fn rule(self) -> SpecRule {
        match self {
            Self::Tag => SpecRule::TYP_102,
            Self::Names => SpecRule::TYP_67,
            Self::Unknown => SpecRule::TYP_103,
        }
    }
}

pub(super) fn deriving(p: &mut Parser<'_>) {
    if !p.at(SyntaxKind::DerivingKw) {
        return;
    }
    let deriving = p.start();
    p.bump();
    if p.expect(SyntaxKind::LParen) {
        p.list(SyntaxKind::RParen, |p| {
            let derived = p.start();
            types::type_name(p);
            let mut ok = true;
            if p.at(SyntaxKind::LParen) {
                let trait_name = p.previous_text().to_owned();
                p.bump();
                ok = function_and_settings(p, &trait_name);
            }
            let kind = if ok {
                SyntaxKind::DerivedTrait
            } else {
                SyntaxKind::Error
            };
            derived.complete(p, kind);
        });
    }
    deriving.complete(p, SyntaxKind::DerivingClause);
}

/// Nothing can be derived for an effect.
pub(super) fn nothing_for_an_effect(p: &mut Parser<'_>) {
    if !p.at(SyntaxKind::DerivingKw) {
        return;
    }
    p.error(
        SpecRule::TYP_24,
        "an effect cannot have `deriving`: if another program handles the effect, write \
         `let api: Api = remote.api(\"/api/notes\", version: \"1\")` below it and run \
         `asterion api write`",
    );
    let deriving = p.start();
    p.bump();
    if p.eat(SyntaxKind::LParen) {
        p.skip_until(TokenSet::new(&[SyntaxKind::RParen]));
        p.eat(SyntaxKind::RParen);
    } else {
        p.eat(SyntaxKind::UpperIdent);
    }
    deriving.complete(p, SyntaxKind::Error);
}

/// What stands after `(` of a derived trait of a type, and the `)` after it: the function, and then what
/// the trait has to know, each with its name. Returns whether it fits.
fn function_and_settings(p: &mut Parser<'_>, trait_name: &str) -> bool {
    let mut ok = true;
    let mut has_function = false;
    let mut seen: Vec<Setting> = Vec::new();
    if p.at(SyntaxKind::RParen) {
        p.expected("a lowercase name");
        ok = false;
    }
    p.list(SyntaxKind::RParen, |p| {
        if p.nth(1) == SyntaxKind::Colon {
            ok &= setting(p, &mut seen);
        } else if p.at(SyntaxKind::Quote) {
            p.error(
                SpecRule::TYP_39,
                format!(
                    "a text in `{trait_name}(...)` needs a name before it, as in \
                     `{trait_name}(tag: \"type\")` or `{trait_name}(names: \"camelCase\")`"
                ),
            );
            p.skip_until(ENDS);
            ok = false;
        } else if has_function && p.at(SyntaxKind::LowerIdent) {
            p.error(
                SpecRule::MOD_21,
                "`Decode( )` on a type takes the one function that checks the value",
            );
            p.skip_until(ENDS);
            ok = false;
        } else if !seen.is_empty() && p.at(SyntaxKind::LowerIdent) {
            let function = p.current_text().to_owned();
            p.error(
                SpecRule::TYP_39,
                format!(
                    "the function that checks the values comes first, as in `{trait_name}({function}, \
                     names: \"camelCase\")`"
                ),
            );
            p.skip_until(ENDS);
            ok = false;
        } else {
            has_function = p.expect(SyntaxKind::LowerIdent);
        }
    });
    ok
}

/// Where a part in `( )` ends.
const ENDS: TokenSet = TokenSet::new(&[SyntaxKind::Comma, SyntaxKind::RParen]);

/// Reads `tag: "kind"`, `names: "camelCase"`, or `unknown: Ignored`. Returns whether it is there once
/// and known.
fn setting(p: &mut Parser<'_>, seen: &mut Vec<Setting>) -> bool {
    let found = Setting::ALL
        .into_iter()
        .find(|setting| p.at_word(setting.label()));
    let Some(found) = found else {
        let [tag, names, unknown] = Setting::ALL.map(Setting::example);
        let message = format!(
            "there is no setting `{}`; the settings of a trait are `{tag}`, `{names}`, and \
             `{unknown}`",
            p.current_text()
        );
        p.error(SpecRule::TYP_39, message);
        p.skip_until(ENDS);
        return false;
    };
    if seen.contains(&found) {
        let message = format!("`{}` is given twice; leave one out", found.label());
        p.error(SpecRule::TYP_39, message);
        p.skip_until(ENDS);
        return false;
    }
    seen.push(found);
    let setting = p.start();
    p.bump();
    p.bump();
    value(p, found);
    setting.complete(p, SyntaxKind::DerivedSetting);
    true
}

/// What stands after the `:`.
fn value(p: &mut Parser<'_>, of: Setting) {
    let is_word = matches!(p.current(), SyntaxKind::LowerIdent | SyntaxKind::UpperIdent);
    let is_text = p.at(SyntaxKind::Quote) || p.at(SyntaxKind::RawQuote);
    let example = of.example();
    match of {
        Setting::Names | Setting::Tag if is_word => {
            let what = if of == Setting::Tag {
                "the value of `tag`"
            } else {
                "the value of `names`"
            };
            let message = format!("{what} is a text in quotes, as in `{example}`");
            p.error(of.rule(), message);
            p.skip_token();
        }
        Setting::Names | Setting::Tag => atoms::expect_string(p),
        Setting::Unknown if is_word && p.current_text() == "Ignored" => p.bump(),
        Setting::Unknown if is_word => {
            p.error(
                of.rule(),
                format!(
                    "the only value of `unknown` is `Ignored`, as in `{example}`; without it, a \
                     name that the type does not have is an error"
                ),
            );
            p.skip_token();
        }
        Setting::Unknown => {
            p.error(
                of.rule(),
                format!("write `Ignored` after `unknown:`, as in `{example}`"),
            );
            if is_text {
                let text = p.start();
                atoms::expect_string(p);
                text.complete(p, SyntaxKind::Error);
            }
        }
    }
}
