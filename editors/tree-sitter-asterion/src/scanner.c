#include "tree_sitter/parser.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum TokenType {
  BLOCK_COMMENT,
  STRING_CONTENT,
  RAW_STRING_CONTENT,
  RAW_STRING_END,
  NO_NEWLINE,
  VALUE_FOLLOWS,
};

void *tree_sitter_asterion_external_scanner_create(void) {
  return NULL;
}

void tree_sitter_asterion_external_scanner_destroy(void *payload) {
  (void)payload;
}

unsigned tree_sitter_asterion_external_scanner_serialize(void *payload, char *buffer) {
  (void)payload;
  (void)buffer;
  return 0;
}

void tree_sitter_asterion_external_scanner_deserialize(
    void *payload,
    const char *buffer,
    unsigned length) {
  (void)payload;
  (void)buffer;
  (void)length;
}

static void advance(TSLexer *lexer) {
  lexer->advance(lexer, false);
}

static void skip(TSLexer *lexer) {
  lexer->advance(lexer, true);
}

static bool scan_block_comment(TSLexer *lexer) {
  if (lexer->lookahead != '/') {
    return false;
  }
  advance(lexer);
  if (lexer->lookahead != '*') {
    return false;
  }
  advance(lexer);

  unsigned depth = 1;
  while (depth > 0 && !lexer->eof(lexer)) {
    if (lexer->lookahead == '/') {
      advance(lexer);
      if (lexer->lookahead == '*') {
        advance(lexer);
        depth++;
      }
    } else if (lexer->lookahead == '*') {
      advance(lexer);
      if (lexer->lookahead == '/') {
        advance(lexer);
        depth--;
      }
    } else {
      advance(lexer);
    }
  }

  lexer->mark_end(lexer);
  lexer->result_symbol = BLOCK_COMMENT;
  return depth == 0;
}

static bool scan_string_content(TSLexer *lexer) {
  bool has_content = false;

  while (!lexer->eof(lexer)) {
    if (lexer->lookahead == '"' || lexer->lookahead == '\\') {
      break;
    }
    if (lexer->lookahead == '$') {
      lexer->mark_end(lexer);
      advance(lexer);
      if (lexer->lookahead == '{') {
        break;
      }
      has_content = true;
      lexer->mark_end(lexer);
      continue;
    }
    advance(lexer);
    has_content = true;
    lexer->mark_end(lexer);
  }

  if (has_content) {
    lexer->result_symbol = STRING_CONTENT;
    return true;
  }
  return false;
}

static bool scan_raw_string(TSLexer *lexer, bool allow_content, bool allow_end) {
  bool has_content = false;

  while (!lexer->eof(lexer)) {
    if (lexer->lookahead == '"') {
      lexer->mark_end(lexer);
      advance(lexer);
      if (lexer->lookahead == '"') {
        advance(lexer);
        if (lexer->lookahead == '"') {
          if (has_content) {
            lexer->result_symbol = RAW_STRING_CONTENT;
            return true;
          }
          if (allow_end) {
            advance(lexer);
            lexer->mark_end(lexer);
            lexer->result_symbol = RAW_STRING_END;
            return true;
          }
          return false;
        }
      }
      if (!allow_content) {
        return false;
      }
      has_content = true;
      lexer->mark_end(lexer);
      continue;
    }

    if (!allow_content) {
      return false;
    }

    if (lexer->lookahead == '$') {
      lexer->mark_end(lexer);
      advance(lexer);
      if (lexer->lookahead == '{') {
        break;
      }
      if (lexer->lookahead == '$') {
        advance(lexer);
        if (lexer->lookahead == '{') {
          break;
        }
      }
      has_content = true;
      lexer->mark_end(lexer);
      continue;
    }

    advance(lexer);
    has_content = true;
    lexer->mark_end(lexer);
  }

  if (has_content) {
    lexer->result_symbol = RAW_STRING_CONTENT;
    return true;
  }
  return false;
}

bool tree_sitter_asterion_external_scanner_scan(
    void *payload,
    TSLexer *lexer,
    const bool *valid_symbols) {
  (void)payload;

  if (valid_symbols[STRING_CONTENT]) {
    if (scan_string_content(lexer)) {
      return true;
    }
  }

  if (valid_symbols[RAW_STRING_CONTENT] || valid_symbols[RAW_STRING_END]) {
    if (scan_raw_string(lexer, valid_symbols[RAW_STRING_CONTENT], valid_symbols[RAW_STRING_END])) {
      return true;
    }
  }

  // After `stop`, where a value can only follow on the same line, with a space before it.
  if (valid_symbols[VALUE_FOLLOWS] && lexer->lookahead == ' ') {
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
      skip(lexer);
    }
    int32_t next = lexer->lookahead;
    bool is_word = (next >= 'a' && next <= 'z') || (next >= 'A' && next <= 'Z') ||
                   (next >= '0' && next <= '9') || next == '_';
    if (is_word || next == '"' || next == '\'' || next == '(' || next == '[' || next == '{') {
      lexer->mark_end(lexer);
      lexer->result_symbol = VALUE_FOLLOWS;
      return true;
    }
  }

  if (valid_symbols[NO_NEWLINE]) {
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t') {
      skip(lexer);
    }
    if (lexer->lookahead == '(' || lexer->lookahead == '[' || lexer->lookahead == '?') {
      lexer->mark_end(lexer);
      lexer->result_symbol = NO_NEWLINE;
      return true;
    }
    if (valid_symbols[BLOCK_COMMENT] && lexer->lookahead == '/') {
      if (scan_block_comment(lexer)) {
        return true;
      }
    }
    return false;
  }

  if (valid_symbols[BLOCK_COMMENT]) {
    while (lexer->lookahead == ' ' || lexer->lookahead == '\t' ||
           lexer->lookahead == '\r' || lexer->lookahead == '\n') {
      skip(lexer);
    }
    if (scan_block_comment(lexer)) {
      return true;
    }
  }

  return false;
}
