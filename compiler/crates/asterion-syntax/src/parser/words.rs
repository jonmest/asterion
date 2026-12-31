//! Words that have a meaning only at certain places, and that are names everywhere else (GRM-06).
//! The lexer reads them as names, and the parser decides here which one it is.

use asterion_spec::SpecRule;

use super::{Braces, NameCase, Parser, Spacing};
use crate::SyntaxKind;
use crate::kind::{TokenSet, WORDS};

/// What can start the value after `handle`. A `(` and a `[`, which can also follow a function or an
/// array with this name, need a closer look.
const VALUE: TokenSet = TokenSet::new(&[
    SyntaxKind::LowerIdent,
    SyntaxKind::UpperIdent,
    SyntaxKind::Integer,
    SyntaxKind::Float,
    SyntaxKind::Char,
    SyntaxKind::TrueKw,
    SyntaxKind::FalseKw,
    SyntaxKind::SelfKw,
    SyntaxKind::SelfTypeKw,
    SyntaxKind::IfKw,
    SyntaxKind::MatchKw,
    SyntaxKind::ForKw,
    SyntaxKind::WhileKw,
    SyntaxKind::FnKw,
    SyntaxKind::Bang,
]);

/// Words that start a declaration together with the name after them.
const NAMED: TokenSet = TokenSet::new(&[
    SyntaxKind::ImportKw,
    SyntaxKind::TypeKw,
    SyntaxKind::TraitKw,
    SyntaxKind::EffectKw,
]);

const MODES: TokenSet = TokenSet::new(&[
    SyntaxKind::LocalKw,
    SyntaxKind::KeptKw,
    SyntaxKind::UniqueKw,
    SyntaxKind::OnceKw,
]);

impl Parser<'_> {
    /// The word that the token `ahead` places ahead would be at the right place.
    fn word(&self, ahead: usize) -> Option<SyntaxKind> {
        if self.nth(ahead) != SyntaxKind::LowerIdent {
            return None;
        }
        let text = self.input.text(self.position + ahead);
        let index = WORDS.binary_search_by_key(&text, |(word, _)| word).ok()?;
        WORDS.get(index).map(|(_, kind)| *kind)
    }

    /// Whether the token `ahead` places ahead would be a word at the right place.
    pub(crate) fn is_word(&self, ahead: usize) -> bool {
        self.word(ahead).is_some()
    }

    /// Whether the word `kind` is written here, where it has its meaning.
    pub(crate) fn at_keyword(&self, kind: SyntaxKind) -> bool {
        self.word(0) == Some(kind)
    }

    /// Reads the word `kind` if it is written here, where it has its meaning.
    pub(crate) fn eat_keyword(&mut self, kind: SyntaxKind) -> bool {
        let found = self.at_keyword(kind);
        if found {
            self.bump_as(kind);
        }
        found
    }

    /// The word that starts a declaration, where nothing but a declaration can be.
    pub(crate) fn declaration_word(&self) -> SyntaxKind {
        self.word(0).unwrap_or_else(|| self.current())
    }

    /// Whether a declaration with one of the words that can also be names starts here. What
    /// follows the word on its line shows it.
    pub(crate) fn at_declaration_word(&self) -> bool {
        let Some(word) = self.word(0) else {
            return false;
        };
        if self.spacing(1) == Spacing::NewLine {
            return false;
        }
        let next = self.nth(1);
        let is_name = matches!(next, SyntaxKind::UpperIdent | SyntaxKind::LowerIdent);
        if word == SyntaxKind::PubKw {
            let is_pkg = next == SyntaxKind::LParen && self.input.text(self.position + 2) == "pkg";
            is_pkg || is_name || next.is_keyword_token()
        } else if word == SyntaxKind::OpaqueKw {
            self.word(1) == Some(SyntaxKind::TypeKw)
        } else if word == SyntaxKind::ImplKw {
            is_name || self.has_name_after_brackets()
        } else if matches!(word, SyntaxKind::ExternKw | SyntaxKind::TestKw) {
            // Without a space, it is a template with this tag.
            next == SyntaxKind::Quote && self.spacing(1) == Spacing::SameLine
        } else {
            NAMED.contains(word) && is_name
        }
    }

    /// Whether `impl[T] Name` is here, and not a position in an array, as in `impl[0]`.
    fn has_name_after_brackets(&self) -> bool {
        if self.nth(1) != SyntaxKind::LBracket {
            return false;
        }
        let after = self.after_brackets(1);
        self.nth(after) == SyntaxKind::UpperIdent && self.spacing(after) != Spacing::NewLine
    }

    /// Where the code goes on after the bracket that opens `start` places ahead.
    pub(super) fn after_brackets(&self, start: usize) -> usize {
        let mut depth = 0_usize;
        let mut ahead = start;
        loop {
            let kind = self.nth(ahead);
            if matches!(
                kind,
                SyntaxKind::LParen | SyntaxKind::LBracket | SyntaxKind::LBrace
            ) {
                depth += 1;
            } else if matches!(
                kind,
                SyntaxKind::RParen | SyntaxKind::RBracket | SyntaxKind::RBrace
            ) {
                depth = depth.saturating_sub(1);
            }
            if kind == SyntaxKind::EndOfFile {
                return ahead;
            }
            ahead += 1;
            if depth == 0 {
                return ahead;
            }
        }
    }

    /// The mode here, such as `local`, if a type, `self`, or something else that is no end of a
    /// name follows it. In `local: i32`, it is a name.
    pub(crate) fn mode(&self) -> Option<SyntaxKind> {
        let mode = self.word(0).filter(|word| MODES.contains(*word))?;
        let next = self.nth(1);
        let is_type = matches!(
            next,
            SyntaxKind::LowerIdent | SyntaxKind::UpperIdent | SyntaxKind::LParen
        );
        (is_type || next.is_keyword_token()).then_some(mode)
    }

    /// Whether `handle` starts an expression here, because a value follows it.
    pub(crate) fn at_handle(&self) -> bool {
        if !self.at_keyword(SyntaxKind::HandleKw) || self.spacing(1) == Spacing::NewLine {
            return false;
        }
        let next = self.nth(1);
        if next == SyntaxKind::LBrace {
            // In a header, the block belongs to what is around it, as in `if handle { ... }`.
            self.braces() == Braces::Allowed
        } else if matches!(next, SyntaxKind::LParen | SyntaxKind::LBracket) {
            self.has_clauses()
        } else if matches!(
            next,
            SyntaxKind::Quote | SyntaxKind::RawQuote | SyntaxKind::Question
        ) {
            // `handle ?body { ... }` has a hole, `handle?` passes a failure on, and `handle"..."` is
            // a template.
            self.spacing(1) == Spacing::SameLine
        } else {
            VALUE.contains(next)
        }
    }

    /// Whether `handle (value) { clauses }` is here, and not a call of a function with the name
    /// `handle`: braces follow on the line that are empty or have a `=>` of their own. In a
    /// header, the last braces belong to what is around it.
    fn has_clauses(&self) -> bool {
        let mut ahead = self.after_brackets(1);
        while self.spacing(ahead) != Spacing::NewLine {
            let kind = self.nth(ahead);
            if matches!(
                kind,
                SyntaxKind::EndOfFile
                    | SyntaxKind::Comma
                    | SyntaxKind::Semicolon
                    | SyntaxKind::RParen
                    | SyntaxKind::RBracket
                    | SyntaxKind::RBrace
            ) {
                return false;
            }
            let after = self.after_brackets(ahead);
            if kind == SyntaxKind::LBrace && self.holds_clauses(ahead) {
                return self.braces() == Braces::Allowed || self.nth(after) == SyntaxKind::LBrace;
            }
            ahead = after;
        }
        false
    }

    /// Whether the braces that open `start` places ahead are empty or have a `=>` of their own.
    fn holds_clauses(&self, start: usize) -> bool {
        let mut ahead = start + 1;
        if self.nth(ahead) == SyntaxKind::RBrace {
            return true;
        }
        while !matches!(self.nth(ahead), SyntaxKind::RBrace | SyntaxKind::EndOfFile) {
            if self.nth(ahead) == SyntaxKind::FatArrow {
                return true;
            }
            ahead = self.after_brackets(ahead);
        }
        false
    }

    /// Whether `resume` goes on with the handled code here, because a clause is around it.
    pub(crate) fn at_resume(&self) -> bool {
        self.clauses > 0 && self.at_keyword(SyntaxKind::ResumeKw)
    }

    /// Whether `stop` ends the `handle` here, because a clause is around it.
    pub(crate) fn at_stop(&self) -> bool {
        self.clauses > 0 && self.at_keyword(SyntaxKind::StopKw)
    }

    /// Runs `parse` for a clause of a `handle`.
    pub(crate) fn within_clause(&mut self, parse: impl FnOnce(&mut Self)) {
        self.clauses += 1;
        parse(self);
        self.clauses -= 1;
    }

    /// Reports a variable in a clause that has a name which is a word there.
    pub(crate) fn check_bound_name(&mut self) {
        if self.at_resume() {
            self.error(
                SpecRule::GRM_06,
                "in a clause of `handle`, `resume` goes on with the handled code: choose another \
                 name, such as `resume_value`",
            );
        } else if self.at_stop() {
            self.error(
                SpecRule::GRM_06,
                "in a clause of `handle`, `stop` ends the `handle`: choose another name, such as \
                 `stop_value`",
            );
        }
    }
}

/// Another name that is always valid where a name belongs.
pub(super) fn suggested_name(word: &str, case: NameCase) -> String {
    let mut name = String::new();
    for (index, ch) in word.chars().enumerate() {
        if index == 0 {
            let first = match case {
                NameCase::Upper => ch.to_ascii_uppercase(),
                NameCase::Lower => ch.to_ascii_lowercase(),
            };
            name.push(first);
        } else {
            name.push(ch);
        }
    }
    name.push_str(match case {
        NameCase::Upper => "Value",
        NameCase::Lower => "_value",
    });
    name
}
