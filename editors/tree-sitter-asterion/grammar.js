/// <reference types="tree-sitter-cli/dsl" />

const PREC = {
  CLOSURE: 1,
  ASSIGN: 2,
  PIPELINE: 3,
  OR: 4,
  AND: 5,
  COMPARE: 6,
  RANGE: 7,
  ADD: 8,
  MUL: 9,
  UNARY: 10,
  POSTFIX: 11,
  RECORD: 12,
};

const commaSep = (rule) => optional(commaSep1(rule));
const commaSep1 = (rule) => seq(rule, repeat(seq(',', rule)), optional(','));

module.exports = grammar({
  name: 'asterion',

  extras: ($) => [
    /[ \t\r\n]/,
    $.doc_comment,
    $.line_comment,
    $.block_comment,
  ],

  externals: ($) => [
    $.block_comment,
    $._string_content,
    $._raw_string_content,
    $._raw_string_end,
    $._no_newline,
    $._value_follows,
  ],

  word: ($) => $._ident_token,

  supertypes: ($) => [
    $._declaration,
    $._statement,
    $._expression,
    $._type,
    $._pattern,
  ],

  conflicts: ($) => [
    [$.type_name],
    [$.type_name, $._primary_expression],
    [$.effect_row],
    [$.block_call_expression, $._primary_expression],
    [$._expression, $.block_call_expression],
    [$.record_field_init, $.field_pattern],
    [$._primary_expression, $.rest_pattern],
    [$._primary_expression, $.negative_literal_pattern],
    [$._primary_expression, $.field_pattern],
    [$.block, $.field_patterns],
    [$.list_expression, $.list_pattern],
    [$.tuple_expression, $.tuple_pattern],
    [$.block, $.handle_expression],
    [$._primary_expression, $._pattern_atom],
    [$.block, $.match_expression],
    // `handle(a)` is a call until clauses follow (GRM-06).
    [$.identifier, $.handle_expression],
    // `stop` is a name outside of clauses (GRM-06).
    [$.identifier, $.stop_expression],
  ],

  rules: {
    source_file: ($) => repeat(choice($.import_declaration, $._declaration)),

    // -------------------------------------------------------------------------
    // Comments
    // -------------------------------------------------------------------------
    doc_comment: (_) => token(seq('///', /[^\n]*/)),
    line_comment: (_) => token(seq('//', /([^/\n][^\n]*)?/)),

    // -------------------------------------------------------------------------
    // Imports
    // -------------------------------------------------------------------------
    import_declaration: ($) =>
      seq(
        // With it, the import passes on names (MOD-33).
        optional($.visibility),
        'import',
        field('path', $.module_path),
        optional(seq('(', commaSep1($._imported_name), ')')),
        optional(seq('as', field('alias', $.identifier))),
      ),

    _imported_name: ($) => choice($.identifier, $.type_identifier, $.primitive_type),

    module_path: ($) => seq($.identifier, repeat(seq('/', $.identifier))),

    // -------------------------------------------------------------------------
    // Declarations
    // -------------------------------------------------------------------------
    _declaration: ($) =>
      choice(
        $.function_declaration,
        $.type_declaration,
        $.trait_declaration,
        $.impl_declaration,
        $.effect_declaration,
        $.constant_declaration,
        $.extern_declaration,
        $.test_declaration,
      ),

    visibility: ($) => seq('pub', optional(seq('(', 'pkg', ')'))),

    function_declaration: ($) =>
      seq(
        optional($.visibility),
        $.function_signature,
        choice(
          field('body', $.block),
          seq('=', field('body', $._expression)),
        ),
      ),

    function_signature: ($) =>
      seq(
        'fn',
        field('name', $.identifier),
        optional(field('type_parameters', $.type_parameters)),
        field('parameters', $.parameters),
        // Only `main` can leave it out (PRG-78).
        optional(seq('->', field('return_type', $._type))),
        optional(seq('does', field('effects', $.effect_row))),
      ),

    parameters: ($) => seq('(', commaSep($.parameter), ')'),

    parameter: ($) =>
      choice(
        seq(optional($.mode_modifier), 'self'),
        seq(
          optional('mut'),
          field('name', $.identifier),
          ':',
          field('type', $._type),
          optional(field('values_from', $.values_from)),
          // A default value (EXP-08).
          optional(seq('=', field('default', $._expression))),
        ),
      ),

    // The trait that makes the values of a text with a tag: `values: Array[SqlPart] from ToSql`.
    values_from: ($) => seq('from', $.type_name),

    type_parameters: ($) => seq('[', commaSep1(choice($.type_parameter, $.self_bound)), ']'),

    // What one function of a trait needs of a type of the trait: `[Self.Item: Zero]` (TYP-104).
    self_bound: ($) =>
      seq('Self', '.', field('name', $.type_identifier), ':', field('bounds', $.trait_bounds)),

    type_parameter: ($) =>
      seq(
        optional('once'),
        field('name', $.type_identifier),
        optional(seq(':', field('bounds', $.trait_bounds))),
      ),

    trait_bounds: ($) => seq($.trait_bound, repeat(seq('+', $.trait_bound))),

    trait_bound: ($) =>
      seq(
        field('trait', $.type_name),
        optional(seq('[', commaSep1($.associated_type_constraint), ']')),
      ),

    associated_type_constraint: ($) =>
      seq(field('name', $.type_identifier), '=', field('type', $._type)),

    type_declaration: ($) =>
      seq(
        optional($.visibility),
        optional('opaque'),
        'type',
        field('name', $.type_identifier),
        optional(field('type_parameters', $.type_parameters)),
        '=',
        field('body', choice($.record_fields, $.sum_variants, $._type)),
        optional($.deriving_clause),
      ),

    record_fields: ($) => seq('{', commaSep($.record_field), '}'),

    record_field: ($) =>
      seq(
        field('name', $.identifier),
        optional(field('outside', $.outside_name)),
        ':',
        field('type', $._type),
      ),

    // The name for other programs: `user_id as "userId": u32`.
    outside_name: ($) => seq('as', field('text', $.string_literal)),

    // The first `|` may be left out when another variant follows on the line.
    sum_variants: ($) =>
      choice(
        repeat1(seq('|', $.variant)),
        seq($.variant, repeat1(seq('|', $.variant))),
      ),

    variant: ($) =>
      seq(
        field('name', $.type_identifier),
        optional(field('outside', $.outside_name)),
        optional(
          choice(
            seq('(', commaSep($._type), ')'),
            $.record_fields,
          ),
        ),
        optional(field('others', $.other_names)),
      ),

    // The variant takes every name that the others do not have: `Other(String) as _`.
    other_names: (_) => seq('as', '_'),

    deriving_clause: ($) =>
      seq('deriving', '(', commaSep($.deriving_item), ')'),

    deriving_item: ($) =>
      seq(
        field('trait', $.type_name),
        optional(
          seq('(', commaSep(choice(field('arg', $.identifier), $.derived_setting)), ')'),
        ),
      ),

    // What the trait has to know of the form for other programs:
    // `Codec(tag: "kind", names: "camelCase", unknown: Ignored)`.
    derived_setting: ($) =>
      choice(
        seq(choice('tag', 'names'), ':', field('text', $.string_literal)),
        seq('unknown', ':', field('word', $.type_identifier)),
      ),

    trait_declaration: ($) =>
      seq(
        optional($.visibility),
        'trait',
        field('name', $.type_identifier),
        choice(
          // A name for several traits: `trait Codec = Encode + Decode`.
          seq('=', $.type_name, repeat1(seq('+', $.type_name))),
          seq(
            optional(seq(':', field('bounds', $.trait_bounds))),
            '{',
            repeat(
              choice(
                seq($.associated_type_declaration, optional(choice(',', ';'))),
                $.function_declaration,
                seq($.function_signature, optional(choice(',', ';'))),
              ),
            ),
            '}',
          ),
        ),
      ),

    associated_type_declaration: ($) =>
      seq('type', field('name', $.type_identifier)),

    impl_declaration: ($) =>
      seq(
        'impl',
        optional(field('type_parameters', $.type_parameters)),
        field('trait', $.type_name),
        'for',
        field('type', $._type),
        '{',
        repeat(
          choice(
            seq($.associated_type_binding, optional(choice(',', ';'))),
            $.function_declaration,
          ),
        ),
        '}',
      ),

    associated_type_binding: ($) =>
      seq('type', field('name', $.type_identifier), '=', field('type', $._type)),

    effect_declaration: ($) =>
      seq(
        optional($.visibility),
        'effect',
        field('name', $.type_identifier),
        choice(
          seq('=', field('row', $.effect_row)),
          seq(
            optional(field('type_parameters', $.type_parameters)),
            '{',
            repeat(seq($.function_signature, optional(choice(',', ';')))),
            '}',
            optional($.deriving_clause),
          ),
        ),
      ),

    constant_declaration: ($) =>
      seq(
        optional($.visibility),
        'let',
        field('name', $.identifier),
        optional(seq(':', field('type', $._type))),
        '=',
        field('value', $._expression),
      ),

    test_declaration: ($) =>
      seq('test', field('name', $.string_literal), field('body', $.block)),

    extern_declaration: ($) =>
      seq(
        'extern',
        field('abi', $.string_literal),
        optional(seq('from', field('source', $.string_literal))),
        '{',
        repeat(
          seq(
            optional($.visibility),
            choice($.function_signature, $.built_in_type),
            optional(choice(',', ';')),
          ),
        ),
        '}',
      ),

    // A type that is built into the language, in the library (TYP-105).
    built_in_type: ($) =>
      seq(
        'type',
        field('name', choice($.type_identifier, $.primitive_type)),
        optional(field('type_parameters', $.type_parameters)),
      ),

    // -------------------------------------------------------------------------
    // Types
    // -------------------------------------------------------------------------
    _type: ($) =>
      choice(
        $.mode_type,
        $.generic_type,
        $.type_name,
        $.tuple_type,
        $.function_type,
      ),

    mode_modifier: (_) => choice('local', 'kept', 'unique', 'once'),

    mode_type: ($) => seq($.mode_modifier, $._type),

    primitive_type: (_) =>
      choice(
        'i8',
        'i16',
        'i32',
        'i64',
        'u8',
        'u16',
        'u32',
        'u64',
        'usize',
        'f32',
        'f64',
      ),

    type_name: ($) =>
      choice(
        seq(
          repeat(seq($.identifier, '.')),
          choice($.type_identifier, $.self_type, $.primitive_type),
        ),
        seq(
          repeat(seq($.identifier, '.')),
          choice($.type_identifier, $.self_type),
          '.',
          $.type_identifier,
        ),
      ),

    generic_type: ($) =>
      seq(field('type', $.type_name), field('arguments', $.type_arguments)),

    type_arguments: ($) => seq('[', commaSep1($._type), ']'),

    tuple_type: ($) => seq('(', commaSep($._type), ')'),

    function_type: ($) =>
      prec.right(
        seq(
          'fn',
          '(',
          commaSep($._type),
          ')',
          '->',
          field('return_type', $._type),
          optional(seq('does', field('effects', $.function_effect_row))),
        ),
      ),

    effect_row: ($) =>
      choice(
        seq($.effect_ref, repeat(seq(',', $.effect_ref))),
        seq('(', commaSep($.effect_ref), ')'),
      ),

    function_effect_row: ($) =>
      choice(
        $.effect_ref,
        seq('(', commaSep($.effect_ref), ')'),
      ),

    effect_ref: ($) =>
      seq(
        field('name', $.type_name),
        optional(field('arguments', $.type_arguments)),
      ),

    // -------------------------------------------------------------------------
    // Blocks & Statements
    // -------------------------------------------------------------------------
    block: ($) => seq('{', repeat(seq($._statement, optional(';'))), '}'),

    _statement: ($) =>
      choice(
        $.let_statement,
        $.defer_statement,
        $.with_statement,
        $.assignment_statement,
        $._expression,
      ),

    let_statement: ($) =>
      seq(
        'let',
        choice(
          seq('mut', field('name', $.identifier)),
          field('pattern', $._pattern),
        ),
        optional(seq(':', field('type', $._type))),
        '=',
        field('value', $._expression),
        // The block for a value that the pattern does not fit (EXP-53).
        optional(seq('else', field('alternative', $.block))),
      ),

    defer_statement: ($) => seq('defer', $._expression),

    // `with f(a)` or `with x, y = f(a)` passes the rest of its block to the call (EXP-51).
    with_statement: ($) =>
      seq(
        'with',
        optional(
          seq(
            field('parameter', $.with_parameter),
            repeat(seq(',', field('parameter', $.with_parameter))),
            '=',
          ),
        ),
        field('call', $._expression),
      ),

    // A name or `_`, with or without a type. Other patterns are rare here and are left out,
    // because they cannot be told from the start of the call.
    with_parameter: ($) =>
      seq(
        field('pattern', choice($.identifier, $.wildcard)),
        optional(seq(':', field('type', $._type))),
      ),

    assignment_statement: ($) =>
      prec.right(
        PREC.ASSIGN,
        seq(
          field(
            'left',
            choice(
              $.identifier,
              $.field_expression,
              $.tuple_index_expression,
              $.index_expression,
            ),
          ),
          field('operator', choice('=', '+=', '-=', '*=', '/=', '%=')),
          field('right', $._expression),
        ),
      ),

    // -------------------------------------------------------------------------
    // Expressions
    // -------------------------------------------------------------------------
    _expression: ($) =>
      choice(
        $.closure_expression,
        $.return_expression,
        $.stop_expression,
        $.break_expression,
        $.continue_expression,
        $.pipeline_expression,
        $.binary_expression,
        $.range_expression,
        $.unary_expression,
        $.field_expression,
        $.tuple_index_expression,
        $.call_expression,
        $.block_call_expression,
        $.index_expression,
        $.try_expression,
        $._primary_expression,
      ),

    closure_expression: ($) =>
      prec.right(
        PREC.CLOSURE,
        seq(
          'fn',
          '(',
          commaSep($.closure_parameter),
          ')',
          choice(
            seq(
              '->',
              field('return_type', $._type),
              optional(seq('does', field('effects', $.effect_row))),
              field('body', $.block),
            ),
            field('body', choice($.assignment_statement, $._expression)),
          ),
        ),
      ),

    closure_parameter: ($) =>
      seq(
        field('pattern', $._pattern),
        optional(seq(':', field('type', $._type))),
      ),

    return_expression: ($) =>
      prec.right(PREC.CLOSURE, seq('return', optional($._expression))),

    // `stop value` in a clause ends the `handle` (EFF-13). `stop` alone and `stop(a)` look like names.
    stop_expression: ($) =>
      prec.right(
        PREC.CLOSURE,
        prec.dynamic(1, seq('stop', $._value_follows, field('value', $._expression))),
      ),

    break_expression: (_) => 'break',
    continue_expression: (_) => 'continue',

    pipeline_expression: ($) =>
      prec.left(
        PREC.PIPELINE,
        seq(
          field('left', $._expression),
          '|>',
          field('right', $._expression),
        ),
      ),

    binary_expression: ($) => {
      const table = [
        [PREC.OR, '||'],
        [PREC.AND, '&&'],
        [PREC.COMPARE, choice('==', '!=', '<', '<=', '>', '>=')],
        [PREC.ADD, choice('+', '-')],
        [PREC.MUL, choice('*', '/', '%')],
      ];
      return choice(
        ...table.map(([precedence, operator]) =>
          prec.left(
            precedence,
            seq(
              field('left', $._expression),
              field('operator', operator),
              field('right', $._expression),
            ),
          ),
        ),
      );
    },

    range_expression: ($) =>
      prec.left(
        PREC.RANGE,
        seq(
          field('start', $._expression),
          field('operator', choice('..', '..=')),
          field('end', $._expression),
        ),
      ),

    unary_expression: ($) =>
      prec(
        PREC.UNARY,
        seq(
          field('operator', choice('-', '!')),
          field('operand', $._expression),
        ),
      ),

    field_expression: ($) =>
      prec.left(
        PREC.POSTFIX,
        seq(
          field('value', $._expression),
          '.',
          field('field', choice($.identifier, $.type_identifier)),
        ),
      ),

    // `.title` or `.pool.size` with nothing before the first dot (EXP-67).
    named_field_expression: ($) =>
      // The next name belongs to the path, and is no field of what stands before it.
      prec.right(repeat1(seq('.', field('field', $.identifier)))),

    tuple_index_expression: ($) =>
      prec.left(
        PREC.POSTFIX,
        seq(field('value', $._expression), '.', field('index', $.tuple_index)),
      ),

    call_expression: ($) =>
      prec.left(
        PREC.POSTFIX,
        seq(
          field('function', $._expression),
          $._no_newline,
          field('arguments', $.arguments),
        ),
      ),

    // `f(a) { body }` and `f { body }`: the block is the last argument (EXP-50). After `if`,
    // `while`, `match`, `handle`, and `in`, the `{` belongs to them, so a reading that fails there is dropped.
    block_call_expression: ($) =>
      prec.dynamic(
        1,
        seq(
          field('function', choice($.identifier, $.field_expression, $.call_expression)),
          field('block', $.block),
        ),
      ),

    arguments: ($) => seq('(', commaSep($.argument), ')'),

    // `_` is a gap, which makes the call a function that waits for the argument (EXP-11).
    argument: ($) =>
      choice(
        $.wildcard,
        seq(
          field('name', $.identifier),
          ':',
          optional(field('value', choice($.wildcard, $._expression))),
        ),
        $._expression,
      ),

    index_expression: ($) =>
      prec.left(
        PREC.POSTFIX,
        seq(
          field('value', $._expression),
          $._no_newline,
          '[',
          field('index', $._expression),
          ']',
        ),
      ),

    try_expression: ($) =>
      prec.left(PREC.POSTFIX, seq(field('value', $._expression), $._no_newline, '?')),

    _primary_expression: ($) =>
      choice(
        $.named_field_expression,
        $.integer_literal,
        $.float_literal,
        $.char_literal,
        $.string_literal,
        $.raw_string_literal,
        $.tagged_template,
        $.boolean_literal,
        $.self,
        $.self_type,
        $.primitive_type,
        $.identifier,
        $.type_identifier,
        $.parenthesized_expression,
        $.tuple_expression,
        $.list_expression,
        $.record_expression,
        $.record_update_expression,
        $.block,
        $.if_expression,
        $.match_expression,
        $.handle_expression,
        $.for_expression,
        $.while_expression,
      ),

    parenthesized_expression: ($) => seq('(', $._expression, ')'),

    tuple_expression: ($) =>
      choice(
        seq('(', ')'),
        seq('(', $._expression, ',', commaSep($._expression), ')'),
      ),

    list_expression: ($) =>
      seq('[', commaSep(choice($.spread_element, $._expression)), ']'),

    spread_element: ($) => seq('..', $._expression),

    record_expression: ($) =>
      prec(
        PREC.RECORD,
        seq(
          field('type', $.type_name),
          '{',
          commaSep($.record_field_init),
          '}',
        ),
      ),

    record_field_init: ($) =>
      seq(
        field('name', $.identifier),
        optional(seq(':', field('value', $._expression))),
      ),

    // `{ ..order, total: 5 }` (EXP-23)
    record_update_expression: ($) =>
      seq(
        '{',
        '..',
        field('base', $._expression),
        ',',
        commaSep1(seq(field('name', $.identifier), optional(seq(':', field('value', $._expression))))),
        '}',
      ),

    // An `else` after the block belongs to the `if`, and not to a `let` around it (EXP-53).
    if_expression: ($) =>
      prec.right(seq(
        'if',
        choice(
          $.let_condition,
          field('condition', $._expression),
        ),
        field('consequence', $.block),
        optional(
          seq('else', field('alternative', choice($.if_expression, $.block))),
        ),
      )),

    let_condition: ($) =>
      seq('let', field('pattern', $._pattern), '=', field('value', $._expression)),

    match_expression: ($) =>
      seq('match', field('value', $._expression), '{', repeat($.match_arm), '}'),

    match_arm: ($) =>
      seq(
        field('pattern', $._pattern),
        optional(seq('if', field('guard', $._expression))),
        '=>',
        field('body', choice($.assignment_statement, $._expression)),
        optional(choice(',', ';')),
      ),

    handle_expression: ($) =>
      seq(
        'handle',
        // The scanner gives it before a `(`, where the arguments of a call could start.
        optional($._no_newline),
        field('value', $._expression),
        '{',
        repeat($.handle_clause),
        '}',
      ),

    handle_clause: ($) =>
      seq(
        choice(
          seq(
            field('effect', $.effect_ref),
            '.',
            field('operation', $.identifier),
            '(',
            commaSep($._pattern),
            ')',
          ),
          seq('return', field('pattern', $._pattern)),
        ),
        '=>',
        field('body', choice($.assignment_statement, $._expression)),
        optional(choice(',', ';')),
      ),

    for_expression: ($) =>
      seq(
        'for',
        field('pattern', $._pattern),
        optional(seq(':', field('type', $._type))),
        'in',
        field('iterable', $._expression),
        field('body', $.block),
      ),

    while_expression: ($) =>
      seq(
        'while',
        choice($.let_condition, field('condition', $._expression)),
        field('body', $.block),
      ),

    // -------------------------------------------------------------------------
    // Patterns
    // -------------------------------------------------------------------------
    _pattern: ($) => choice($.or_pattern, $._pattern_atom),

    or_pattern: ($) =>
      prec.left(
        seq(
          optional('|'),
          $._pattern_atom,
          repeat1(seq('|', $._pattern_atom)),
        ),
      ),

    _pattern_atom: ($) =>
      choice(
        $.wildcard,
        $.negative_literal_pattern,
        $.integer_literal,
        $.float_literal,
        $.char_literal,
        $.string_literal,
        $.boolean_literal,
        $.tagged_text_pattern,
        $.binding_pattern,
        $.constructor_pattern,
        $.record_pattern,
        $.parenthesized_pattern,
        $.tuple_pattern,
        $.list_pattern,
        $.identifier,
      ),

    negative_literal_pattern: ($) =>
      seq('-', choice($.integer_literal, $.float_literal)),

    binding_pattern: ($) =>
      seq(field('name', $.identifier), '@', field('pattern', $._pattern_atom)),

    constructor_pattern: ($) =>
      prec.right(
        seq(
          field('type', $.type_name),
          optional(
            choice(
              seq('(', commaSep($._pattern), ')'),
              $.field_patterns,
            ),
          ),
        ),
      ),

    record_pattern: ($) => $.field_patterns,

    field_patterns: ($) =>
      seq('{', commaSep(choice($.rest_pattern, $.field_pattern)), '}'),

    field_pattern: ($) =>
      seq(
        field('name', $.identifier),
        optional(seq(':', field('pattern', $._pattern))),
      ),

    rest_pattern: ($) => seq('..', optional(field('name', $.identifier))),

    parenthesized_pattern: ($) => seq('(', $._pattern, ')'),

    tuple_pattern: ($) =>
      choice(
        seq('(', ')'),
        seq('(', $._pattern, ',', commaSep($._pattern), ')'),
      ),

    list_pattern: ($) =>
      seq('[', commaSep(choice($.rest_pattern, $._pattern)), ']'),

    // -------------------------------------------------------------------------
    // Literals & Identifiers
    // -------------------------------------------------------------------------
    boolean_literal: (_) => choice('true', 'false'),

    integer_literal: (_) =>
      token(
        seq(
          choice(
            /0x[0-9a-fA-F][0-9a-fA-F_]*/,
            /0o[0-7][0-7_]*/,
            /0b[01][01_]*/,
            /[0-9][0-9_]*/,
          ),
          optional(choice('i8', 'i16', 'i32', 'i64', 'u8', 'u16', 'u32', 'u64', 'usize')),
        ),
      ),

    float_literal: (_) =>
      token(
        seq(
          choice(
            /[0-9][0-9_]*\.[0-9][0-9_]*([eE][+-]?[0-9][0-9_]*)?/,
            /[0-9][0-9_]*[eE][+-]?[0-9][0-9_]*/,
          ),
          optional(choice('f32', 'f64')),
        ),
      ),

    tuple_index: (_) => /[0-9]+/,

    char_literal: ($) =>
      seq(
        "'",
        choice($.char_escape_sequence, /[^'\\]/),
        "'",
      ),

    char_escape_sequence: (_) =>
      token.immediate(seq('\\', choice(/[nrt\\'$]/, /u\{[0-9a-fA-F]+\}/))),

    string_literal: ($) =>
      seq(
        '"',
        repeat(
          choice(
            $.escape_sequence,
            $.interpolation,
            alias($._string_content, $.string_content),
          ),
        ),
        '"',
      ),

    escape_sequence: (_) =>
      token.immediate(seq('\\', choice(/[nrt\\"$]/, /u\{[0-9a-fA-F]+\}/))),

    // In a tagged template, a backslash that begins no escape is text, as in regex"\w+".
    _backslash: (_) => token.immediate(/\\/),

    raw_string_literal: ($) =>
      seq(
        '"""',
        repeat(
          choice(
            $.raw_escape_sequence,
            $.interpolation,
            alias($._raw_string_content, $.string_content),
          ),
        ),
        alias($._raw_string_end, '"""'),
      ),

    raw_escape_sequence: (_) => token.immediate('$${'),

    interpolation: ($) => seq('${', $._expression, '}'),

    tagged_template: ($) =>
      seq(
        field('tag', $.identifier),
        choice(
          seq(
            alias(token.immediate('"""'), '"""'),
            repeat(
              choice(
                $.raw_escape_sequence,
                $.interpolation,
                alias($._raw_string_content, $.string_content),
              ),
            ),
            alias($._raw_string_end, '"""'),
          ),
          seq(
            alias(token.immediate('"'), '"'),
            repeat(
              choice(
                $.escape_sequence,
                alias($._backslash, $.string_content),
                $.interpolation,
                alias($._string_content, $.string_content),
              ),
            ),
            '"',
          ),
        ),
      ),

    // `path"/orders/${id}"`, which takes a value apart (EXP-68).
    tagged_text_pattern: ($) =>
      seq(
        field('tag', $.identifier),
        choice(
          seq(
            alias(token.immediate('"""'), '"""'),
            repeat(
              choice(
                $.raw_escape_sequence,
                $.pattern_interpolation,
                alias($._raw_string_content, $.string_content),
              ),
            ),
            alias($._raw_string_end, '"""'),
          ),
          seq(
            alias(token.immediate('"'), '"'),
            repeat(
              choice(
                $.escape_sequence,
                alias($._backslash, $.string_content),
                $.pattern_interpolation,
                alias($._string_content, $.string_content),
              ),
            ),
            '"',
          ),
        ),
      ),

    pattern_interpolation: ($) =>
      seq('${', choice($.wildcard, $.identifier, $.rest_pattern), '}'),

    self: (_) => 'self',
    self_type: (_) => 'Self',
    wildcard: (_) => '_',
    _ident_token: (_) => /[a-z_][a-zA-Z0-9_]*/,
    // Also the words that have a meaning only at certain places (GRM-06).
    identifier: ($) =>
      choice(
        $._ident_token,
        'as',
        'from',
        'pkg',
        'import',
        'pub',
        'type',
        'opaque',
        'trait',
        'impl',
        'effect',
        'extern',
        'test',
        'local',
        'kept',
        'unique',
        'once',
        'handle',
        'stop',
        'names',
        'tag',
        'unknown',
      ),
    type_identifier: (_) => /[A-Z][a-zA-Z0-9_]*/,
  },
});
