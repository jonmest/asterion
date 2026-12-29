# 01 — Lexical Structure

## 1. Source Encoding & Whitespace
- **[LEX-01]** Source files SHALL be encoded in valid UTF-8; invalid byte sequences are a compile-time error. A byte order mark at the start of a file is ignored.
- **[LEX-02]** The file extension for Asterion source files SHALL be `.ast`.
- **[LEX-03]** Whitespace characters (space `0x20`, horizontal tab `0x09`, carriage return `0x0D`, line feed `0x0A`) separate tokens and are otherwise insignificant, except where line feeds terminate expressions per `[LEX-25]`.
- **[LEX-26]** **Signs that turn text around:** U+202A to U+202E and U+2066 to U+2069 change the direction of the text after them, so that code looks different from what it does. They are a compile-time error everywhere in a file, also in comments and in every form of text. In a string between `"`, the escape stands for such a sign, as in `"\u{202e}"`. Letters of languages that are written from right to left need none of them.

## 2. Comments
- **[LEX-04]** Line comments start with `//` and extend to the next line feed or EOF.
- **[LEX-05]** Doc comments start with `///`, contain Markdown, and attach to the immediately following declaration, field, variant, or operation, or to an import that passes on names, for which it is the heading of a group in the documentation (`[CMD-06]`). A doc comment at the top of a file, followed by a blank line, documents the module. Anywhere else, a doc comment is a compile-time error.
- **[LEX-06]** Block comments are delimited by `/*` and `*/` and SHALL support arbitrary nesting. A line break inside one counts as a line break.

## 3. Identifiers & Naming Conventions
- **[LEX-07]** Value, field, function, and module identifiers SHALL start with a lowercase ASCII letter (`a`–`z`) or `_`, followed by zero or more ASCII alphanumerics or `_` (`[a-z_][a-zA-Z0-9_]*`).
- **[LEX-08]** Type, variant, trait, and effect identifiers SHALL start with an uppercase ASCII letter (`A`–`Z`), followed by zero or more ASCII alphanumerics or `_` (`[A-Z][a-zA-Z0-9_]*`).
- **[LEX-09]** A standalone `_` is the wildcard token and SHALL NOT be bound as a readable identifier.
- **[LEX-10]** A typed hole is written `?` or `?name`, with no whitespace before the name. `[GRM-15]` distinguishes it from the postfix operator `?`.

## 4. Keywords
- **[LEX-11]** **Reserved words** SHALL NOT be used as names. They are the words that can stand where a name can, so that code with such a name would have two readings:
  - `let`, `defer`, and `with` begin a statement, and `mut` stands before a name.
  - `fn`, `if`, `match`, `for`, `while`, `return`, `break`, and `continue` begin an expression.
  - `else`, `does`, and `deriving` go on with the code before them, also at the start of a line (`[GRM-01]`), and `in` ends a pattern.
  - `true`, `false`, `self`, and `Self` are values and a type.

  Using one as a name SHALL be reported at the word, saying that it is a word of the language, and suggesting another name. All other words with a meaning, such as `type` and `handle`, have it only at certain places and MAY be names (`[GRM-06]`). `try` is no word of the language. Where it stands before an expression, as in languages that have it, the message says what to write instead (`[EFF-19]`).

## 5. Literals
- **[LEX-12]** Integer literals support decimal (`42`), hexadecimal (`0x2A`), octal (`0o52`), and binary (`0b101010`) forms, with optional `_` visual separators (`1_000_000`).
- **[LEX-13]** Integer literals MAY carry an explicit type suffix (`i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, `usize`).
  - A literal without a suffix takes the type expected at that point, so `let x: i64 = 5` is valid. If nothing is expected, it is an `i32`. Float literals work the same way and fall back to `f64`.
  - An integer literal is also accepted where a float is expected, if the float can represent it exactly.
  - A literal that does not fit its type is a compile-time error.
- **[LEX-14]** Floating-point literals require digits on both sides of `.` (`3.14`, not `.5` or `3.`), support scientific notation (`1e-9`, `2.5E4`), and optional `f32`/`f64` suffixes (default `f64`). Directly after a `.`, digits are a tuple index instead, so `pair.0.1` means `(pair.0).1`.
- **[LEX-15]** Character literals are delimited by single quotes (`'a'`, `'\n'`, `'\u{1F600}'`) and represent a single Unicode scalar value (`Char`). They support the escapes of `[LEX-16]`, with `\'` instead of `\"`.
- **[LEX-16]** String literals are delimited by double quotes (`"..."`), are UTF-8 encoded, and support standard escapes (`\n`, `\r`, `\t`, `\\`, `\"`, `\$`, `\u{...}`). A `\` that begins none of them is an error, except in the text of a tagged template (`[EXP-29]`).
- **[LEX-17]** Multiline raw strings are delimited by `"""`: the text starts on the line after the opening quotes, and the closing quotes are on a line of their own; leading indentation matching the closing `"""` is stripped at compile time. Escapes are not processed, but interpolation is; `$${` produces a literal `${`.

## 6. Interpolation & Tagged Templates
- **[LEX-18]** Unescaped `${expr}` inside a string literal is interpolation; nested `{` and `}` inside `expr` SHALL be balanced by the lexer. `{`, `}`, and `$` on their own are ordinary characters.
- **[LEX-19]** A tagged template consists of a value identifier immediately followed by a string literal with no intervening whitespace (`sql"..."`, `html"..."`).
- **[LEX-20]** When lexing a tagged template, the lexer SHALL emit alternating static string fragment tokens and interpolated expression token streams, never concatenating them.

## 7. Operators & Punctuation
- **[LEX-21]** Delimiters: `( )`, `[ ]`, `{ }`
- **[LEX-22]** Punctuation: `,`, `:`, `.`, `..`, `..=`, `->`, `=>`, `|`, `/`, `?`, `=`, `;`, `@`
- **[LEX-23]** Operators:
  - Pipeline: `|>`
  - Arithmetic: `+`, `-`, `*`, `/`, `%`
  - Comparison: `==`, `!=`, `<`, `<=`, `>`, `>=`
  - Logical: `&&`, `||`, `!`
  - Assignment (`[EXP-54]`): `+=`, `-=`, `*=`, `/=`, `%=`
- **[LEX-24]** The lexer SHALL NOT support user-defined custom infix operators in v1.

## 8. Line Termination
- **[LEX-25]** Semicolons (`;`) are optional; newlines end statements as defined in `[GRM-01]`–`[GRM-04]`.
