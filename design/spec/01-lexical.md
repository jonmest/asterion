# 01 — Lexical Structure

## 1. Source Encoding & Whitespace
- **[LEX-01]** Source files SHALL be encoded in valid UTF-8; invalid byte sequences are a compile-time error.
- **[LEX-02]** The file extension for Asterion source files SHALL be `.ast`.
- **[LEX-03]** Whitespace characters (space `0x20`, horizontal tab `0x09`, carriage return `0x0D`, line feed `0x0A`) separate tokens and are otherwise insignificant, except where line feeds terminate expressions per `[LEX-25]`.

## 2. Comments
- **[LEX-04]** Line comments start with `//` and extend to the next line feed or EOF.
- **[LEX-05]** Doc comments start with `///` and attach to the immediately following declaration.
- **[LEX-06]** Block comments are delimited by `/*` and `*/` and SHALL support arbitrary nesting.

## 3. Identifiers & Naming Conventions
- **[LEX-07]** Value, field, function, and module identifiers SHALL start with a lowercase ASCII letter (`a`–`z`) or `_`, followed by zero or more ASCII alphanumerics or `_` (`[a-z_][a-zA-Z0-9_]*`).
- **[LEX-08]** Type, variant, trait, and effect identifiers SHALL start with an uppercase ASCII letter (`A`–`Z`), followed by zero or more ASCII alphanumerics or `_` (`[A-Z][a-zA-Z0-9_]*`).
- **[LEX-09]** A standalone `_` is the wildcard token and SHALL NOT be bound as a readable identifier.
- **[LEX-10]** Typed holes are lexed as `?` immediately followed by a valid value identifier (`?[a-z_][a-zA-Z0-9_]*`) or standalone `?`.

## 4. Keywords
- **[LEX-11]** The following tokens are reserved keywords and SHALL NOT be used as identifiers:
  - Declarations: `module`, `import`, `pub`, `type`, `opaque`, `unboxed`, `trait`, `impl`, `effect`, `fn`, `let`, `mut`, `extern`, `test`, `deriving`
  - Control flow: `match`, `if`, `else`, `for`, `while`, `in`, `break`, `continue`, `return`, `defer`, `handle`, `resume`, `with`
  - Modes & literals: `local`, `unique`, `once`, `true`, `false`

## 5. Literals
- **[LEX-12]** Integer literals support decimal (`42`), hexadecimal (`0x2A`), octal (`0o52`), and binary (`0b101010`) forms, with optional `_` visual separators (`1_000_000`).
- **[LEX-13]** Integer literals MAY carry an explicit type suffix (`i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, `usize`); Unsuffixed integer literals default to i32 (avoiding BigInt overhead on JS for everyday counters).
- **[LEX-14]** Floating-point literals require digits on both sides of `.` (`3.14`, not `.5` or `3.`), support scientific notation (`1e-9`, `2.5E4`), and optional `f32`/`f64` suffixes (default `f64`).
- **[LEX-15]** Character literals are delimited by single quotes (`'a'`, `'\n'`, `'\u{1F600}'`) and represent a single Unicode scalar value (`Char`).
- **[LEX-16]** String literals are delimited by double quotes (`"..."`), are UTF-8 encoded, and support standard escapes (`\n`, `\r`, `\t`, `\\`, `\"`, `\{`, `\u{...}`).
- **[LEX-17]** Multiline raw strings are delimited by `"""` on their own lines; leading indentation matching the closing `"""` is stripped at compile time.

## 6. Interpolation & Tagged Templates
- **[LEX-18]** Unescaped `{expr}` inside a string literal enters interpolation mode; nested `{` and `}` inside `expr` SHALL be balanced by the lexer.
- **[LEX-19]** A tagged template consists of a value identifier immediately followed by a string literal with no intervening whitespace (`sql"..."`, `html"..."`).
- **[LEX-20]** When lexing a tagged template, the lexer SHALL emit alternating static string fragment tokens and interpolated expression token streams, never concatenating them.

## 7. Operators & Punctuation
- **[LEX-21]** Delimiters: `( )`, `[ ]`, `{ }`
- **[LEX-22]** Punctuation: `,`, `:`, `.`, `..`, `..=`, `->`, `=>`, `|`, `/`, `?`, `=`
- **[LEX-23]** Operators:
  - Pipeline: `|>`
  - Arithmetic: `+`, `-`, `*`, `/`, `%`
  - Comparison: `==`, `!=`, `<`, `<=`, `>`, `>=`
  - Logical: `&&`, `||`, `!`
- **[LEX-24]** The lexer SHALL NOT support user-defined custom infix operators in v1.

## 8. Line Termination
- **[LEX-25]** Semicolons (`;`) are optional; newlines terminate expressions except when the previous token cannot end an expression (e.g., binary operator, `,`, `=`, `(`, `[`, `{`) or the next non-whitespace token is a continuation operator (`|>`, `.`, `+`, `-`, `*`, `/`, `&&`, `||`).
