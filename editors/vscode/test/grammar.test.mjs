import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const vsctm = require("vscode-textmate");
const oniguruma = require("vscode-oniguruma");

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const extRoot = path.resolve(__dirname, "..");
const repoRoot = path.resolve(extRoot, "../..");
const grammarPath = path.join(extRoot, "syntaxes/asterion.tmLanguage.json");

const wasmBin = fs.readFileSync(
  require.resolve("vscode-oniguruma/release/onig.wasm"),
).buffer;

await oniguruma.loadWASM(wasmBin);

const registry = new vsctm.Registry({
  onigLib: Promise.resolve({
    createOnigScanner: (sources) => new oniguruma.OnigScanner(sources),
    createOnigString: (str) => new oniguruma.OnigString(str),
  }),
  loadGrammar: async (scopeName) => {
    if (scopeName === "source.asterion") {
      const content = fs.readFileSync(grammarPath, "utf8");
      return vsctm.parseRawGrammar(content, grammarPath);
    }
    return null;
  },
});

const grammar = await registry.loadGrammar("source.asterion");
assert.ok(grammar, "Failed to load source.asterion grammar");

function tokenize(source) {
  let ruleStack = vsctm.INITIAL;
  const lines = source.split(/\r?\n/);
  const result = [];
  for (const line of lines) {
    const lineTokens = grammar.tokenizeLine(line, ruleStack);
    ruleStack = lineTokens.ruleStack;
    result.push(
      lineTokens.tokens.map((t) => ({
        text: line.slice(t.startIndex, t.endIndex),
        scopes: t.scopes,
      })),
    );
  }
  return { lines: result, finalStack: ruleStack };
}

function findToken(tokens, text) {
  for (const line of tokens.lines) {
    for (const tok of line) {
      if (tok.text === text) return tok;
    }
  }
  return null;
}

function assertScope(tokens, text, expectedScope) {
  const tok = findToken(tokens, text);
  assert.ok(tok, `Token ${JSON.stringify(text)} not found`);
  assert.ok(
    tok.scopes.some((s) => s === expectedScope || s.startsWith(expectedScope + ".")),
    `Token ${JSON.stringify(text)} expected scope ${expectedScope}, got ${JSON.stringify(tok.scopes)}`,
  );
}

// 1. Targeted scope assertions covering all Asterion lexical features
const sample = `/// Module doc comment
import std/text as text
pub(pkg) type Line = { from: i32, to: i32 }
extern "js" from "./mod.js" {
  fn host_call(x: f64) -> Bool
}
pub fn demo[T: Ord](x: T) -> String does Fail[T] {
  /* outer /* nested */ comment */
  let n = i32.parse("42\\n")?
  let s = "val = \${Point { x: 1, y: 2 }}"
  let raw = """
    literal \$\${not_interp} and \${n}
  """
  let q = sql"SELECT * FROM t WHERE id = \${n}"
  let c = '\\u{1F600}'
  let hex = 0x2Au32
  let Some(first) = found else { return n }
  n |> helper(_)
}`;

const sampleTokens = tokenize(sample);
assertScope(sampleTokens, "/// Module doc comment", "comment.line.documentation.asterion");
assertScope(sampleTokens, "import", "keyword.control.import.asterion");
assertScope(sampleTokens, "as", "keyword.control.import.as.asterion");
assertScope(sampleTokens, "pkg", "keyword.other.pkg.asterion");
assertScope(sampleTokens, "from", "variable.other.asterion");
assertScope(sampleTokens, "i32", "support.type.primitive.asterion");
assertScope(sampleTokens, "demo", "entity.name.function.asterion");
assertScope(sampleTokens, "Ord", "entity.name.type.asterion");
assertScope(sampleTokens, "String", "support.type.primitive.asterion");
assertScope(sampleTokens, "does", "keyword.control.asterion");
assertScope(sampleTokens, " nested ", "comment.block.asterion");
assertScope(sampleTokens, "parse", "entity.name.function.call.asterion");
assertScope(sampleTokens, "\\n", "constant.character.escape.asterion");
assertScope(sampleTokens, "${", "punctuation.section.interpolation.begin.asterion");
assertScope(sampleTokens, "Point", "entity.name.type.asterion");
assertScope(sampleTokens, "$${", "constant.character.escape.asterion");
assertScope(sampleTokens, "sql", "entity.name.function.tagged-template.asterion");
assertScope(sampleTokens, "\\u{1F600}", "constant.character.escape.asterion");
assertScope(sampleTokens, "0x2Au32", "constant.numeric.hex.asterion");
assertScope(sampleTokens, "else", "keyword.control.asterion");
assertScope(sampleTokens, "return", "keyword.control.asterion");
assertScope(sampleTokens, "|>", "keyword.operator.pipeline.asterion");
assertScope(sampleTokens, "helper", "entity.name.function.call.asterion");

// An import that passes on names (MOD-33).
for (const start of ["pub import", "pub(pkg) import"]) {
  const passedOn = tokenize(`${start} std/yaml/parser (parse)`);
  assertScope(passedOn, "pub", "storage.modifier.visibility.asterion");
  assertScope(passedOn, "import", "keyword.control.import.asterion");
  assertScope(passedOn, "std/yaml/parser", "entity.name.namespace.asterion");
}

// The names of an import, and its alias after them (MOD-08).
for (const source of [
  "import std/text/html (Html, escape) as safe",
  "import std/text/html (\n  Html,\n  escape,\n) as safe",
]) {
  const named = tokenize(source);
  assertScope(named, "std/text/html", "entity.name.namespace.asterion");
  assertScope(named, "Html", "entity.name.type.asterion");
  assertScope(named, "escape", "variable.other.asterion");
  assertScope(named, "as", "keyword.control.import.as.asterion");
  assertScope(named, "safe", "entity.name.namespace.asterion");
}

// The built-in types that the library declares (TYP-105), and what a function of a trait needs (TYP-104).
const builtIn = tokenize('extern "intrinsic" {\n  pub(pkg) type f64\n}\nfn sum[Self.Item: Zero](self) -> Self.Item');
assertScope(builtIn, "type", "keyword.declaration.asterion");
assertScope(builtIn, "f64", "support.type.primitive.asterion");
assertScope(builtIn, "Item", "entity.name.type.asterion");
assertScope(builtIn, "Zero", "entity.name.type.asterion");

// Functions after a pipeline, and a gap (EXP-10, EXP-11).
const piped = tokenize("text |> json.parse? |> Order.new |> clamp(_, max: 9) |> (fn(n) n)");
for (const name of ["parse", "new", "clamp"]) {
  assertScope(piped, name, "entity.name.function.call.asterion");
}
assertScope(piped, "json", "variable.other.asterion");
assertScope(piped, "Order", "entity.name.type.asterion");
assertScope(piped, "_", "variable.language.wildcard.asterion");

// A changed record (EXP-23).
const changed = tokenize("{ ..order, total: 5 }");
assertScope(changed, "..", "keyword.operator.range.asterion");
assertScope(changed, "order", "variable.other.asterion");

// Fields by their names (EXP-67), and a call that goes on in the next line.
const fields = tokenize("show(.title, by: .pool.size)\n  .default(1)\n[.first]");
assertScope(fields, "title", "variable.other.member.asterion");
assertScope(fields, ".pool.size".slice(1), "variable.other.member.asterion");
assertScope(fields, "first", "variable.other.member.asterion");
assertScope(fields, "default", "entity.name.function.call.asterion");

// In a tagged template, a backslash that begins no escape is text; elsewhere it is a mistake.
const escapes = tokenize('let p = regex"\\w+\\.\\n"\nlet s = "\\w"');
assertScope(escapes, "\\w+\\.", "string.quoted.double.tagged.asterion");
assertScope(escapes, "\\n", "constant.character.escape.asterion");
assertScope(escapes, "\\w", "invalid.illegal.escape.asterion");

// The type in a `for` (EXP-19).
const loop = tokenize("for (name, sale): (String, Sale) in sales? {");
assertScope(loop, "Sale", "entity.name.type.asterion");
assertScope(loop, "in", "keyword.control.asterion");

// Words that have a meaning only at certain places are names everywhere else (GRM-06).
const words = [
  ["type Event = { type: String }", "keyword.declaration.type.asterion", "variable.other.asterion"],
  ["fn f(local: local Items)", "variable.other.asterion", "storage.modifier.asterion"],
  ["let handle = handle f() {", "variable.other.asterion", "keyword.control.asterion"],
  ["if handle { handle { f() } {", "variable.other.asterion", "keyword.control.asterion"],
  ["resume(a.resume(1))", "keyword.control.asterion", "entity.name.function.call.asterion"],
  ["    Fail.raise(_) => stop stopped.stop", "keyword.control.asterion", "variable.other.asterion"],
  ["    Log.end() => stop", "keyword.control.asterion"],
  ["let stop = f(stop)", "variable.other.asterion", "variable.other.asterion"],
  ["  as: u8, id as \"ID\": u8", "variable.other.asterion", "keyword.declaration.asterion"],
  ["  | Other(String) as _ deriving (Decode)", "keyword.declaration.asterion"],
  ["  | Other as _", "keyword.declaration.asterion"],
  ["let as = as _b", "variable.other.asterion", "variable.other.asterion"],
  ['test "a" { let test = 1', "keyword.declaration.asterion", "variable.other.asterion"],
];
for (const [line, ...scopes] of words) {
  const word = line.match(/type|local|handle|resume|\bstop\b|test|\bas\b/)[0];
  const found = tokenize(line).lines[0].filter((token) => token.text === word);
  assert.deepEqual(found.map((token) => token.scopes.at(-1)), scopes, line);
}

// How a trait writes names (TYP-67), and a name for several traits (TYP-101).
const derived = tokenize('type User = { names: u8 } deriving (Eq, Codec(check, names: "camelCase"))');
assertScope(derived, "deriving", "keyword.declaration.asterion");
assertScope(derived, "Codec", "entity.name.type.asterion");
assertScope(derived, "names", "variable.other.asterion");
assertScope(derived, "camelCase", "string.quoted.double.asterion");
const outside = tokenize('type A = B { tag: u8 } deriving (Codec(tag: "kind", unknown: Ignored))');
assertScope(outside, "tag", "variable.other.asterion");
assertScope(outside, "unknown", "variable.other.asterion");
assertScope(outside, "Ignored", "entity.name.type.asterion");
assertScope(outside, "kind", "string.quoted.double.asterion");
// The trait that makes the values of a text with a tag (EXP-29).
const tagged = tokenize("fn sql(text: Array[String], values: Array[Part] from query.ToSql) -> Query { from(text) }");
assert.deepEqual(
  tagged.lines[0].filter((token) => token.text === "from").map((token) => token.scopes.at(-1)),
  ["keyword.control.from.asterion", "entity.name.function.call.asterion"],
);
const several = tokenize("pub trait Codec = Encode + Decode");
assertScope(several, "pub", "storage.modifier.asterion");
assertScope(several, "trait", "keyword.declaration.type.asterion");
for (const name of ["Codec", "Encode", "Decode"]) {
  assertScope(several, name, "entity.name.type.asterion");
}

assertScope(tokenize("a.b += 1"), "+=", "keyword.operator.assignment.asterion");

// Verify nested block comment and multiline string close cleanly at EOF
const finalScopes = sampleTokens.finalStack.contentNameScopesList?.toString() ?? "";
assert.equal(finalScopes, "source.asterion", `Unexpected unclosed scope at EOF: ${finalScopes}`);
assert.equal(
  sampleTokens.finalStack.depth,
  1,
  `Expected ruleStack depth 1 at EOF, got ${sampleTokens.finalStack.depth}`,
);

// 2. Tokenize every .ast file in the repository and verify clean EOF state
function collectAstFiles(dir, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) collectAstFiles(full, out);
    else if (entry.name.endsWith(".ast")) out.push(full);
  }
  return out;
}

const astFiles = [
  ...collectAstFiles(path.join(repoRoot, "stdlib")),
  ...collectAstFiles(path.join(repoRoot, "design/examples")),
  ...collectAstFiles(path.join(repoRoot, "tests/conformance")),
].sort();

assert.ok(astFiles.length >= 100, `Expected >=100 .ast files, found ${astFiles.length}`);

for (const file of astFiles) {
  const src = fs.readFileSync(file, "utf8");
  const res = tokenize(src);
  assert.equal(
    res.finalStack.depth,
    1,
    `Unclosed TextMate scope at EOF in ${path.relative(repoRoot, file)} (depth=${res.finalStack.depth})`,
  );
}

console.log(`TextMate grammar tests passed (22 scope assertions + ${astFiles.length} repo .ast files).`);
