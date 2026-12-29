//! What a person writes who knows another language: reported once, with how to write it here
//! (ARC-22). The code is then read as what was most likely meant, so that nothing else is reported.

use asterion_span::TextRange;
use asterion_spec::SpecRule;

use super::{Parser, Spacing};
use crate::kind::TokenSet;
use crate::{SyntaxError, SyntaxKind};

/// Tokens that start an argument, and that never follow a name on its line.
pub(super) const ARGUMENT: TokenSet = TokenSet::new(&[
    SyntaxKind::LowerIdent,
    SyntaxKind::UpperIdent,
    SyntaxKind::Integer,
    SyntaxKind::Float,
    SyntaxKind::Char,
    SyntaxKind::Quote,
    SyntaxKind::RawQuote,
    SyntaxKind::TrueKw,
    SyntaxKind::FalseKw,
]);

/// Words of other languages that take the place of a function, and what to write instead.
const NO_FUNCTIONS: &[(&str, &str)] = &[
    ("throw", "a failure is raised with `Fail.raise(...)`"),
    ("raise", "a failure is raised with `Fail.raise(...)`"),
    ("switch", "to choose between cases, write `match`"),
    ("case", "to choose between cases, write `match`"),
    ("foreach", "to go through values, write `for item in items`"),
    ("unless", "write `if !condition`"),
];

/// Whether there are commas between the arguments of a call without parentheses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Commas {
    Written,
    Missing,
}

/// A word that declares a variable in another language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LetWord {
    /// `var`, whose variable can change.
    Changing,
    /// `const` or `val`.
    Fixed,
}

impl Parser<'_> {
    /// Whether the next token is on the same line and is `kind`.
    fn followed_by(&self, kind: SyntaxKind) -> bool {
        self.nth(1) == kind && self.spacing(1) == Spacing::SameLine
    }

    /// Whether the current token is a word of another language that starts a `let`.
    pub(crate) fn foreign_let(&self) -> Option<LetWord> {
        if !self.followed_by(SyntaxKind::LowerIdent) {
            None
        } else if self.at_word("var") {
            Some(LetWord::Changing)
        } else if self.at_word("const") || self.at_word("val") {
            Some(LetWord::Fixed)
        } else {
            None
        }
    }

    /// Reports the word that [`Parser::foreign_let`] found, and reads it as `let` or `let mut`.
    pub(crate) fn read_foreign_let(&mut self, word: LetWord) {
        let (meant, message) = match word {
            LetWord::Changing => (
                "let mut",
                "a variable that can change is made with `let mut`",
            ),
            LetWord::Fixed => ("let", "a variable is made with `let`"),
        };
        self.error_meant(SpecRule::GRM_21, message.to_owned(), meant);
        self.bump_as(match word {
            LetWord::Changing => SyntaxKind::MutKw,
            LetWord::Fixed => SyntaxKind::LetKw,
        });
    }

    /// Whether the current token is `elif` or a word like it, after the block of an `if`.
    pub(crate) fn at_elif(&self) -> bool {
        let is_word = ["elif", "elsif", "elseif"]
            .iter()
            .any(|word| self.at_word(word));
        is_word && self.nth(1) != SyntaxKind::Eq
    }

    /// Reports the `..` or `...` before a record whose fields another one takes over, and skips it.
    pub(crate) fn skip_spread(&mut self) {
        let is_long = self.nth(1) == SyntaxKind::Dot;
        let base = self.input.text(self.position + 1 + usize::from(is_long));
        let base = if base.starts_with(char::is_alphabetic) {
            base
        } else {
            "point"
        };
        let message = format!(
            "a record with some fields of another one is written as in `{{ {base} with x: 1 }}`"
        );
        self.error(SpecRule::GRM_21, message);
        self.bump();
        if is_long {
            self.bump();
        }
    }

    /// Right after a `..`: reports a third dot, which a person used to other languages writes
    /// (`...tail`), and skips it, so that the rest is read as if there were two (GRM-19).
    pub(crate) fn skip_third_dot(&mut self) {
        if !self.at(SyntaxKind::Dot) || self.spacing(0) != Spacing::Joined {
            return;
        }
        let name = (self.nth(1) == SyntaxKind::LowerIdent && self.spacing(1) == Spacing::Joined)
            .then(|| self.input.text(self.position + 1));
        let message = match name {
            Some(name) => format!("write the rest with two dots, as in `..{name}`"),
            None => "write `..` with two dots, not three".to_owned(),
        };
        let first = self.input.range(self.position.saturating_sub(1));
        let range = first.cover(self.input.range(self.position));
        self.last_error = Some(self.position);
        self.errors
            .push(SyntaxError::new(SpecRule::GRM_19, range, message));
        // Not an error node: the rest is understood, so the code around it is checked.
        self.bump();
    }

    /// Reports `await` or `new` before an expression, and skips it.
    pub(crate) fn skip_prefix_word(&mut self) {
        let is_followed =
            self.followed_by(SyntaxKind::LowerIdent) || self.followed_by(SyntaxKind::UpperIdent);
        let message = if self.at_word("await") {
            "there is no `await`: a call waits until its result is there; leave the word out"
        } else if self.at_word("new") {
            "there is no `new`: a value is created with the name of its type, as in \
             `Point { x: 1 }`"
        } else {
            return;
        };
        if is_followed {
            self.error(SpecRule::GRM_21, message);
            self.skip_token();
        }
    }

    /// Reports a string right after a name that a dot is before, as in `redis.cmd"get ${key}"`, and says whether
    /// there is one: a tag is a name alone (LEX-19).
    pub(crate) fn report_tag_after_dot(&mut self) -> bool {
        let is_string = self.at(SyntaxKind::Quote) || self.at(SyntaxKind::RawQuote);
        if !is_string || self.spacing(0) != Spacing::Joined {
            return false;
        }
        let tag = self.input.text(self.position.saturating_sub(1));
        let message = format!(
            "a tag stands alone before its text: import it by its name, with `with {tag}`, and \
             write `{tag}\"...\"`"
        );
        self.error(SpecRule::GRM_21, message);
        true
    }

    /// Reports `as i64` after an expression, and skips it.
    pub(crate) fn skip_cast(&mut self) {
        let has_type =
            self.followed_by(SyntaxKind::LowerIdent) || self.followed_by(SyntaxKind::UpperIdent);
        if self.at_word("as") && has_type && !self.at_new_statement() {
            self.error(
                SpecRule::GRM_21,
                "there is no `as`: a number becomes one of another type with a function, as in \
                 `count.to_i64()`, and the type of a value is written after its name, as in \
                 `let count: i64 = 5`",
            );
            self.skip_token();
            self.skip_token();
        }
    }

    /// Whether arguments without parentheses follow the name that has just been read, as in
    /// `assert a == b`. Only the name at the start of a statement counts.
    pub(crate) fn at_bare_arguments(&self, name_start: usize) -> bool {
        name_start == self.statement_start
            && self.position > name_start
            && self.at_any(ARGUMENT)
            && !self.at_word("and")
            && !self.at_word("or")
            && self.spacing(0) == Spacing::SameLine
    }

    /// Whether one more argument follows, after one that had no parentheses.
    pub(crate) fn at_next_bare_argument(&self) -> bool {
        self.at_any(ARGUMENT) && self.spacing(0) == Spacing::SameLine
    }

    /// Reports the word before the current token if it takes the place of a function in another
    /// language. `word` is its position.
    pub(crate) fn report_foreign_word(&mut self, word: usize) -> bool {
        let text = self.input.text(word);
        let found = NO_FUNCTIONS.iter().find(|(other, _)| *other == text);
        let Some((_, advice)) = found else {
            return false;
        };
        let message = format!("there is no `{text}`: {advice}");
        let range = self.input.range(word);
        self.errors
            .push(SyntaxError::new(SpecRule::GRM_21, range, message));
        true
    }

    /// Reports the call that was read from `name` on, whose arguments start at `arguments` and
    /// have no parentheses, and maybe no commas between them.
    pub(crate) fn report_bare_call(&mut self, name: usize, arguments: usize, commas: Commas) {
        let (start, first) = (self.input.range(name), self.input.range(arguments));
        let last = self.input.range(self.position.saturating_sub(1));
        let name = self
            .input
            .slice(TextRange::new(start.start(), first.start()));
        let written = first.cover(last);
        let (name, text) = (name.trim_end(), self.input.slice(written));
        let message = if text.contains('\n') || commas == Commas::Missing {
            format!("the arguments of a call go in parentheses, as in `{name}(a, b)`")
        } else {
            format!("the arguments of a call go in parentheses: write `{name}({text})`")
        };
        self.errors
            .push(SyntaxError::new(SpecRule::GRM_01, written, message));
    }

    /// The type that the current token stands for in another language, if it is written in lower
    /// case there.
    pub(crate) fn meant_type(&self) -> Option<&'static str> {
        const TYPES: &[(&str, &str)] = &[
            ("string", "String"),
            ("str", "String"),
            ("bool", "Bool"),
            ("boolean", "Bool"),
            ("char", "Char"),
            ("int", "i32"),
            ("long", "i64"),
            ("float", "f64"),
            ("double", "f64"),
            ("number", "f64"),
            ("void", "Unit"),
        ];
        let found = TYPES.iter().find(|(word, _)| self.at_word(word));
        found.map(|(_, meant)| *meant)
    }

    /// Whether the current token is a word that declares a function in another language.
    pub(crate) fn at_foreign_function(&self) -> bool {
        let is_word = ["def", "func", "function", "fun"]
            .iter()
            .any(|word| self.at_word(word));
        is_word && self.nth(1) == SyntaxKind::LowerIdent
    }

    /// What to write instead of the word at the start of a declaration, if it is known.
    pub(crate) fn foreign_declaration(&self) -> Option<&'static str> {
        const WORDS: &[(&str, &str)] = &[
            (
                "from",
                "names of other modules are imported with `import std/time with Time`",
            ),
            (
                "struct",
                "a record is declared with `type Point = { x: i32, y: i32 }`",
            ),
            (
                "class",
                "there are no classes: a record is declared with `type Point = { x: i32 }`, and \
                 its functions stand next to it",
            ),
            (
                "enum",
                "a type with several cases is declared with `type Color = | Red | Green`",
            ),
            (
                "interface",
                "what types have in common is a `trait`, and what a program asks for is an \
                 `effect`",
            ),
        ];
        let word = WORDS.iter().find(|(word, _)| self.at_word(word));
        word.map(|(_, advice)| *advice)
    }

    /// Whether an arm such as `Named(a) => 2` starts `start` places ahead, on the line of the arm
    /// before it.
    pub(super) fn at_arm(&self, start: usize) -> bool {
        const END: TokenSet = TokenSet::new(&[
            SyntaxKind::EndOfFile,
            SyntaxKind::RBrace,
            SyntaxKind::Semicolon,
            SyntaxKind::Eq,
        ]);
        const PATTERN: TokenSet = TokenSet::new(&[
            SyntaxKind::Underscore,
            SyntaxKind::LParen,
            SyntaxKind::LBracket,
            SyntaxKind::Minus,
        ]);
        if !PATTERN.or(ARGUMENT).contains(self.nth(start)) {
            return false;
        }
        let mut ahead = start;
        while !END.contains(self.nth(ahead)) {
            if self.nth(ahead) == SyntaxKind::FatArrow {
                return true;
            }
            ahead += 1;
            if self.spacing(ahead) == Spacing::NewLine {
                return false;
            }
        }
        false
    }

    /// Whether the token at `position` is on the line of the current one, with nothing that ends
    /// a line between them.
    pub(super) fn is_same_line_as(&self, position: usize) -> bool {
        let after = position + 1..=self.position;
        after
            .into_iter()
            .all(|at| self.input.get(at).spacing != Spacing::NewLine)
    }
}
