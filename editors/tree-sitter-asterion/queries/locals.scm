[
  (block)
  (function_declaration)
  (closure_expression)
  (match_arm)
  (handle_clause)
  (for_expression)
  (while_expression)
  (if_expression)
] @local.scope

(parameter name: (identifier) @local.definition.parameter)
(closure_parameter pattern: (identifier) @local.definition.parameter)
(let_statement name: (identifier) @local.definition.var)
(let_statement pattern: (identifier) @local.definition.var)
(function_signature name: (identifier) @local.definition.function)
(type_parameter name: (type_identifier) @local.definition.type)
(type_declaration name: (type_identifier) @local.definition.type)
(trait_declaration name: (type_identifier) @local.definition.type)
(effect_declaration name: (type_identifier) @local.definition.type)

(identifier) @local.reference
