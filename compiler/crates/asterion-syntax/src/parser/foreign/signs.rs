//! Signs of other languages that Asterion does not have: `::`, the `!` of a macro, `:=`, ranges in
//! patterns, and several names in a `let`. Each is reported once with how to write it, and read as what
//! it was meant for (ARC-22).

use asterion_spec::SpecRule;

use crate::kind::TokenSet;
use crate::parser::Parser;
use crate::{SyntaxFix, SyntaxKind};

/// What the end of a range in a pattern can be.
const ENDS: TokenSet = TokenSet::new(&[
    SyntaxKind::Integer,
    SyntaxKind::Float,
    SyntaxKind::Char,
    SyntaxKind::Minus,
]);

impl Parser<'_> {
    /// Whether `::` and a name follow the value here, as in `i32::parse`.
    pub(crate) fn at_double_colon(&self) -> bool {
        self.at(SyntaxKind::Colon)
            && self.nth(1) == SyntaxKind::Colon
            && matches!(self.nth(2), SyntaxKind::LowerIdent | SyntaxKind::UpperIdent)
            && (0..=2).all(|ahead| self.is_joined(ahead))
    }

    /// Reports the `::` that [`Parser::at_double_colon`] found. The second colon is left, for the
    /// `.` that it stands for.
    pub(crate) fn skip_double_colon(&mut self) {
        let both = self.input.range(self.position);
        let both = both.cover(self.input.range(self.position.saturating_add(1)));
        let fix = SyntaxFix::to(".", both);
        let message = "there is no `::`; write `.`, as in `i32.parse(text)`";
        self.error_with(SpecRule::GRM_21, message, Some(fix));
        self.skip_token();
    }

    /// Whether the `!` of a macro follows the name here, as in `println!(...)` or `vec![...]`.
    pub(crate) fn at_macro(&self) -> bool {
        self.at(SyntaxKind::Bang)
            && self.is_joined(0)
            && matches!(self.nth(1), SyntaxKind::LParen | SyntaxKind::LBracket)
            && self.is_joined(1)
    }

    /// Reports and skips the `!` that [`Parser::at_macro`] found.
    pub(crate) fn skip_macro(&mut self) {
        let message = if self.nth(1) == SyntaxKind::LBracket {
            "there are no macros: an array is written `[1, 2]`, without a name before it"
        } else {
            "there are no macros: a function is called without `!`"
        };
        self.error(SpecRule::GRM_21, message);
        self.skip_token();
    }

    /// Whether a variable is made here with `:=`, as in `count := 5`.
    pub(crate) fn at_short_let(&self) -> bool {
        self.at(SyntaxKind::LowerIdent)
            && self.nth(1) == SyntaxKind::Colon
            && self.nth(2) == SyntaxKind::Eq
            && self.is_joined(2)
    }

    /// Reports the `:=` of a statement that [`Parser::at_short_let`] found, and leaves its `=`. The
    /// name before it was read.
    pub(crate) fn skip_colon_of_let(&mut self, name: &str) {
        let message = format!("a variable is made with `let`, as in `let {name} = 5`");
        self.error(SpecRule::GRM_21, message);
        self.skip_token();
    }

    /// Reports a range in a pattern after its first number or character, and skips it.
    pub(crate) fn skip_range_in_pattern(&mut self) {
        if !matches!(self.current(), SyntaxKind::DotDot | SyntaxKind::DotDotEq)
            || !ENDS.contains(self.nth(1))
        {
            return;
        }
        self.error(
            SpecRule::GRM_21,
            "a pattern has no ranges: give the value a name and a condition, as in \
             `n if n >= 1 && n <= 9 => ...`",
        );
        self.skip_token();
        if self.at(SyntaxKind::Minus) {
            self.skip_token();
        }
        if self.at_any(ENDS) {
            self.skip_token();
        }
    }

    /// Reports the comma of `let a, b = pair`.
    pub(crate) fn report_open_tuple(&mut self) {
        self.error(
            SpecRule::GRM_21,
            "the parts of a tuple are taken apart in parentheses, as in `let (a, b) = pair`; a call \
             that can fail gives one `Result`, and no second value",
        );
    }
}
