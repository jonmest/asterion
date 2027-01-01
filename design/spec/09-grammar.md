# 09 — Grammar

This chapter defines how tokens (`01-lexical.md`) combine into programs. Meaning is defined in the other chapters. The grammar also contains a few words for ideas in `../later/`, such as `unique` and `once`. The compiler understands them and reports that they are not supported yet.

Notation: `"x"` is a literal token, `[ a ]` is optional, `{ a }` is zero or more, `( a | b )` is a choice. `lower` and `Upper` are the identifier classes of `[LEX-07]` and `[LEX-08]`. `list(a)` is zero or more `a` separated by `,`, with an optional trailing comma.

## 1. Newlines & Separators
- **[GRM-01]** Statements end at a newline or `;`. A newline does **not** end a statement when any of these holds:
  - The innermost brackets around it are `( )`, `[ ]`, or the `{ }` of a record or record update.
  - The line is unfinished: its last token cannot end an expression, such as an operator, `,`, `=`, `=>`, `->`, or an opening bracket.
  - The next line starts with `|>`, `->`, `.`, `+`, `*`, `/`, `%`, `&&`, `||`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `..`, `..=`, `else`, `does`, or `deriving`.
  So a statement after a block on the same line, as in `for x in items { ... } finish()`, needs a `;` between them. The message SHALL offer to put it on a line of its own, where the formatter puts it as well.
- **[GRM-02]** A line starting with `-`, `(`, `[`, or `{` begins a new statement, because each of these can start an expression. So does one with `?`, which is an error there (`[GRM-15]`). To split a long expression at `-`, put the operator at the end of the line.
- **[GRM-03]** A line starting with `|` continues the previous line inside a sum type declaration or a pattern.
- **[GRM-04]** Match arms, handler clauses, and the signatures inside `effect`, `trait`, and `extern` are separated by a newline, `,`, or `;`. Record fields and arguments are separated by `,`.

## 2. Files & Declarations
```ebnf
file        = { import } { declaration } ;
import      = [ visibility ] "import" lower { "/" lower }
              [ "(" list(name) ")" ] [ "as" lower ] ;

declaration = [ visibility ] ( function | type_decl | trait | effect | constant )
            | impl | extern | test ;
visibility  = "pub" [ "(" "pkg" ")" ] ;

function    = signature ( block | "=" expr ) ;
signature   = "fn" lower [ generics ] "(" list(param) ")" [ "->" type ] [ "does" row ] ;
param       = [ "local" | "unique" | "once" ] "self" | [ "mut" ] lower ":" type [ "from" type_name ] [ "=" expr ] ;
generics    = "[" list([ "once" ] Upper [ ":" bounds ] | "Self" "." Upper ":" bounds) "]" ;
bounds      = bound { "+" bound } ;
bound       = type_name [ "[" list(Upper "=" type) "]" ] ;

type_decl   = [ "opaque" ] "type" Upper [ generics ] "="
              ( fields | variant { variant } | [ "kept" ] type ) [ "deriving" "(" list(derived) ")" ] ;
derived     = type_name [ "(" list(lower | setting) ")" ] ;
setting     = "tag" ":" string | "names" ":" string | "unknown" ":" "Ignored" ;
variant     = "|" Upper ( [ outside ] [ "(" list(type) ")" | fields ]
              | [ "(" type ")" ] "as" "_" ) ;
fields      = "{" list(lower [ outside ] ":" type) "}" ;
outside     = "as" string ;

trait       = "trait" Upper [ ":" bounds ] "{" { "type" Upper | signature [ block | "=" expr ] } "}"
            | "trait" Upper "=" type_name "+" type_name { "+" type_name } ;
impl        = "impl" [ generics ] type_name "for" type "{" { "type" Upper "=" type | function } "}" ;
effect      = "effect" Upper "=" row
            | "effect" Upper [ generics ] "{" { signature } "}" ;
constant    = "let" lower ":" type "=" expr ;
test        = "test" string block ;
extern      = "extern" string [ "from" string ] "{" { [ visibility ] ( signature | "type" name [ generics ] ) } "}" ;
```
Every function has a `->` with the type of its result, except a `main` that leaves it out (`[PRG-78]`).

- **[GRM-05]** The variants of a sum type have `|` between them: `type Caller = Anyone | Customer(String)`. A `|` MAY also be before the first one, and it SHALL be there if the type has only one variant. `type A = B` is therefore always an alias, and `type A = | B` is always a sum type with one variant. `type A = B(i32)` is an error, because a name followed by `(` cannot be an alias, and the message says that the `|` is missing. If the `B` of `type A = B` is not a name that exists, the message says the same, as the writer may have meant a variant. The formatter writes the first `|` when each variant is on its own line, and leaves it out when all are on one line.
- **[GRM-06]** **Words with a meaning only at certain places:** Everywhere else, these are ordinary names of variables, fields, parameters, functions, and modules:
  - `import`, `pub`, `type`, `opaque`, `trait`, `impl`, `effect`, `extern`, and `test` begin a declaration, and `type` a type in a `trait` or an `impl`. In code, they are names.
  - `as` and `from` stand in an import and an `extern` block, `from` also after the type of a parameter (`[EXP-29]`), `as` also before a name for the outside (`[TYP-67]`) and before the `_` of a variant for everything else (`[TYP-80]`), and `pkg` in `pub(pkg)`.
  - `local`, `kept`, `unique`, and `once` stand before a type, before `self`, or before a type parameter: `items: local Items`, but also `local: i32`.
  - `handle` begins an expression when a value follows it on its line. Before `(` and `[`, where a call of a function `handle` or an element of an array looks the same, it does so only if the `{ }` with the clauses follows as well. So `handle(request)`, `handle.close()`, and `if handle { ... }` use a name.
  - `resume` goes on with the handled code everywhere in the clauses of a `handle`, except after a `.` and as the name of a field or an argument. A variable declared there SHALL NOT have this name.
  - `stop` ends the `handle` in the same places (`[EFF-13]`), and follows the same rules.

## 3. Types
```ebnf
type        = { "local" | "kept" | "unique" | "once" } base_type ;
type_args   = "[" list(type) "]" ;
base_type   = type_name [ type_args ]
            | "(" list(type) ")"
            | "fn" "(" list(type) ")" "->" type [ "does" fn_row ] ;
type_name   = { lower "." } ( ( Upper | "Self" ) [ "." Upper ] | primitive ) ;
row         = effect_ref { "," effect_ref } | fn_row ;
fn_row      = effect_ref | "(" [ list(effect_ref) ] ")" ;
effect_ref  = type_name [ type_args ] ;
```
- **[GRM-07]** An effect row belongs to the nearest function type on its left: in `fn(A) -> fn(B) -> C does E`, the inner function has the effects. Parentheses change this: `fn(A) -> (fn(B) -> C) does E`.
- **[GRM-22]** **Several effects in a type:** In a function type, several effects are written in parentheses, because a list there would run into the commas around it: `body: fn() -> T does (Db, E)`. A row passed as a type argument (`[EFF-38]`) is written the same way: `Job[Net]`, `Job[(Net, Clock)]`. A row without effects is `()`. After `does` in a declaration, the list ends at the body, so it needs no parentheses.
- **[GRM-09]** Primitive type names (`i32`, `f64`, ...) are lowercase by exception to `[LEX-08]` and SHALL NOT be redefined.

## 4. Blocks & Statements
```ebnf
block       = "{" { statement separator } [ statement ] "}" ;
statement   = "let" ( "mut" lower | pattern ) [ ":" type ] "=" expr [ "else" block ]
            | "defer" expr
            | "with" [ closure_param { "," closure_param } "=" ] expr
            | body ;
body        = assignment | expr ;
assignment  = lower { "." lower | "." digits | "[" expr "]" }
              ( "=" | "+=" | "-=" | "*=" | "/=" | "%=" ) expr ;
```
- **[GRM-10]** An assignment, with `=` or with an operator such as `+=`, may appear only as a statement, the body of a match arm or handler clause, or the body of a closure. It SHALL NOT appear inside a larger expression.

## 5. Expressions
```ebnf
expr        = closure
            | "return" [ expr ] | "stop" [ expr ] | "break" | "continue"
            | pipeline ;
closure     = "fn" "(" list(closure_param) ")"
              ( body | "->" type [ "does" row ] block ) ;
closure_param = pattern [ ":" type ] ;

pipeline    = or { "|>" stage { "?" } } ;
stage       = ( name | "Self" ) { "." name } [ arguments ] | "(" expr ")" ;
or          = and { "||" and } ;
and         = compare { "&&" compare } ;
compare     = range [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) range ] ;
range       = sum [ ( ".." | "..=" ) sum ] ;
sum         = product { ( "+" | "-" ) product } ;
product     = unary { ( "*" | "/" | "%" ) unary } ;
unary       = { "-" | "!" } postfix ;
postfix     = primary { "." name | "." digits | call | "[" expr "]" | "?" } ;
call        = arguments [ block ] | block ;

arguments   = "(" list([ lower ":" ] ( expr | "_" ) | lower ":") ")" ;
name        = lower | Upper ;

primary     = literal | template | name | "self" | "Self" | "resume"
            | "(" list(expr) ")"
            | "[" list(expr | ".." expr) "]"
            | type_name "{" list(lower [ ":" expr ]) "}"
            | "{" ".." expr "," list(lower [ ":" expr ]) "}"
            | named_field | block | if | match | handle | for | while ;
named_field = "." lower { "." lower } ;
template    = lower string ;

if          = "if" ( "let" pattern "=" header | header ) block [ "else" ( if | block ) ] ;
match       = "match" header "{" { pattern [ "if" expr ] "=>" body } "}" ;
handle      = "handle" header "{" { clause } "}" ;
clause      = effect_ref "." lower "(" list(pattern) ")" "=>" body
            | "return" pattern "=>" body ;
for         = "for" pattern [ ":" type ] "in" header block ;
while       = "while" ( "let" pattern "=" header | header ) block ;
header      = expr ;
```
- **[GRM-11]** **Precedence**, from loosest to tightest: `|>`, `||`, `&&`, comparisons, ranges, `+ -`, `* / %`, unary `-` and `!`, then `.`, calls, indexing, and `?`. Binary operators group to the left. Comparisons and ranges do not chain: `a < b < c` is a compile-time error.
- **[GRM-12]** A closure, `return`, `stop`, and everything after them extend as far right as possible. To use a closure as an operand, put it in parentheses.
- **[GRM-13]** **Headers:** The expression between `if`, `match`, `handle`, `in`, or `while` and its `{` SHALL NOT contain a record creation (`Order { ... }`) or a block after a call (`[EXP-50]`) unless it is inside parentheses or brackets. The first `{` after the expression therefore always belongs to the `if`, `match`, `handle`, `for`, or `while`. When the block that this `{` starts has no `=>` of its own and ends on a line where another `{`, a comparison, `&&`, or `||` follows it, as in `match f(a) { ... } {` and `if f(a) { ... } == b {`, a person meant a block after a call: the error says so, and says to put the call in parentheses, `match (f(a) { ... }) {`, or to give its value a name with `let` first.
- **[GRM-23]** **A block after a call** (`call`, `[EXP-50]`) starts on the line where the call ends, and only one block follows a call. A block without `arguments` follows only a `lower` name, alone or after `.`. After an `Upper` name, `{` starts a record creation instead. A `stage` of a pipeline has no block.
- **[GRM-14]** In an expression, `[ ]` after a value always means indexing. Type arguments are not written in expressions; annotate the binding instead: `let queue: Queue[i32] = Queue.new()`.
- **[GRM-15]** `?` after an expression is the postfix operator `[EFF-18]`. Where an expression is expected, it is an error, whose message names `todo()` (`[PRG-77]`).
- **[GRM-16]** In a pipeline, a trailing `?` applies to what the function gives: `x |> parse?` means `parse(x)?`, and `x |> read(_, limit)?` means `read(x, limit)?`. In an expression, `_` SHALL stand only for a whole argument of a call (`[EXP-11]`). In `f((_))`, `f(_ + 1)`, `f(_.name)`, `[_]`, and `"${_}"` it does not, and the message says to write a closure. In a pattern, `_` is something else (`[EXP-13]`), and no text can be both a pattern and an expression.
- **[GRM-17]** The range check for a number literal includes a `-` directly before it, so `-2147483648` is a valid `i32`. Precedence is not affected (`[GRM-11]`), so `-2.abs()` would mean `-(2.abs())`, which is -2.
  - **A dot after a negative number:** A person who writes `-5.0.max(0.0)` means the number -5.0. So a `-` before a written number with a dot after it is a compile-time error, and the message shows both forms: `(-5.0).max(0.0)` and `-(5.0.max(0.0))`. After any other value, `-` means the same as ever: `-x.abs()` is `-(x.abs())`.
- **[GRM-18]** `(e)` is grouping, `()` is the `Unit` value, and `(a, b)` is a tuple. `[a, b]` creates a `List` or an `Array` (`[EXP-49]`). `..` may appear once there, before the last item. In `{ ..e, name: e }`, it stands before the first item, and only there (`[EXP-23]`). A `{` with `..` after it always begins a record update, because no statement starts with `..`.

## 6. Patterns
```ebnf
pattern      = [ "|" ] pattern_atom { "|" pattern_atom } ;
pattern_atom = "_" | literal | lower [ "@" pattern_atom ]
             | type_name [ "(" list(pattern) ")" | field_pats ]
             | field_pats
             | "(" list(pattern) ")"
             | "[" list(pattern | ".." [ lower ]) "]"
             | lower string ;            (* each `${ }` has a lower, `_`, or `..` [ lower ] *)
field_pats   = "{" list(lower [ ":" pattern ] | "..") "}" ;
```
- **[GRM-19]** `..` may appear once in a record pattern or between `[ ]`, as the last item. The type name is optional when the type is already known: `{ id, .. }` and `Order { id, .. }` are both allowed.
- **[GRM-21]** Text that does not follow this grammar is a compile-time error. The compiler still reads the rest of the file and reports further errors (`[ARC-02]`).
