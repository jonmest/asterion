; Comments
(line_comment) @comment
(block_comment) @comment
(doc_comment) @comment.documentation

; Keywords
[
  "fn"
  "let"
  "deriving"
  "does"
] @keyword

; Words that are names everywhere but in these positions (GRM-06)
(import_declaration ["import" "as"] @keyword)
(type_declaration ["type" "opaque"] @keyword)
(built_in_type "type" @keyword)
(outside_name "as" @keyword)
(derived_setting ["names" "tag" "unknown"] @variable.parameter)
(values_from "from" @keyword)
(other_names "as" @keyword)
(other_names "_" @variable.builtin)
(associated_type_declaration "type" @keyword)
(associated_type_binding "type" @keyword)
(trait_declaration "trait" @keyword)
(impl_declaration "impl" @keyword)
(effect_declaration "effect" @keyword)
(extern_declaration ["extern" "from"] @keyword)
(test_declaration "test" @keyword)
(visibility ["pub" "pkg"] @keyword.modifier)
(mode_modifier) @keyword.modifier
(type_parameter "once" @keyword.modifier)
(handle_expression "handle" @keyword.conditional)

"mut" @keyword.modifier

[
  "if"
  "else"
  "match"
  "with"
] @keyword.conditional

[
  "for"
  "while"
  "in"
  (break_expression)
  (continue_expression)
] @keyword.repeat

[
  "return"
  "stop"
  "defer"
] @keyword.return

; Builtins & special identifiers
(self) @variable.builtin
(self_type) @type.builtin
(wildcard) @variable.builtin
(boolean_literal) @boolean

; Types
(primitive_type) @type.builtin
(type_identifier) @type

((type_identifier) @type.builtin
  (#any-of? @type.builtin "Bool" "Char" "String" "Unit" "Never"))

; Variants / constructors
(variant name: (type_identifier) @constructor)
(constructor_pattern type: (type_name (type_identifier) @constructor))

; Modules & imports
(module_path (identifier) @module)
(import_declaration alias: (identifier) @module)

; Parameters & fields (before method calls so method calls take precedence)
(parameter name: (identifier) @variable.parameter)
(closure_parameter pattern: (identifier) @variable.parameter)
(record_field name: (identifier) @variable.member)
(record_field_init name: (identifier) @variable.member)
(field_expression field: (identifier) @variable.member)
(named_field_expression field: (identifier) @variable.member)
(field_pattern name: (identifier) @variable.member)
(argument name: (identifier) @variable.parameter)

; Functions & methods
(function_signature name: (identifier) @function)
(call_expression function: (identifier) @function.call)
(call_expression function: (field_expression field: (identifier) @function.method.call))
(pipeline_expression right: (identifier) @function.call)
(pipeline_expression right: (field_expression field: (identifier) @function.method.call))
(handle_clause operation: (identifier) @function.method)
(tagged_template tag: (identifier) @function.call)
(tagged_text_pattern tag: (identifier) @function.call)

; A call of `resume` goes on with the handled code
((call_expression function: (identifier) @keyword.return)
  (#eq? @keyword.return "resume"))

; `stop` alone ends the `handle` with `()`
(handle_clause body: (identifier) @keyword.return
  (#eq? @keyword.return "stop"))

; Literals
(integer_literal) @number
(tuple_index) @number
(float_literal) @number.float
(char_literal) @character
(string_literal) @string
(raw_string_literal) @string
(tagged_template
  [
    "\""
    "\"\"\""
    (string_content)
  ] @string)
(escape_sequence) @string.escape
(char_escape_sequence) @string.escape
(raw_escape_sequence) @string.escape
(tagged_text_pattern
  [
    "\""
    "\"\"\""
    (string_content)
  ] @string)
(escape_sequence) @string.escape
(char_escape_sequence) @string.escape
(raw_escape_sequence) @string.escape

; Operators
[
  "|>"
  "=="
  "!="
  "<"
  "<="
  ">"
  ">="
  "&&"
  "||"
  "!"
  "+"
  "-"
  "*"
  "/"
  "%"
  ".."
  "..="
  "="
  "+="
  "-="
  "*="
  "/="
  "%="
  "->"
  "=>"
  "|"
  "?"
  "@"
] @operator

; Punctuation
[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
] @punctuation.bracket

[
  ","
  ":"
  "."
  ";"
] @punctuation.delimiter

(interpolation
  "${" @punctuation.special
  "}" @punctuation.special)

(pattern_interpolation
  "${" @punctuation.special
  "}" @punctuation.special)

(with_statement
  parameter: (with_parameter
    pattern: (identifier) @variable.parameter))
