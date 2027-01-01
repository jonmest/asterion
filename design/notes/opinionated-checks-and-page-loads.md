# Opinionated Checks, Effect-Constrained Layers, and Typed Page Loads

Ideas surfaced while building and reviewing Scriptorium, aimed at making Asterion nudge authors (and agents) toward clean ML/FP design by default.

Because Asterion intentionally has no global warning suppression (`[ARC-21]`), every built-in warning must have a very low false-positive rate and a clear, idiomatic rewrite.

---

## 1. Built-In Opinionated Warnings

Small, focused checks in `asterion-check` (also surfaced in the editor via `asterion-lsp`):

1. **`Fail[String]` everywhere:**
   - Warn whenever a function or effect declares `Fail[String]`.
   - Rewrite: define a small error sum type (even a single-variant type such as `type EmptyRevision = EmptyRevision`) implementing `Display`, so callers can match on reasons and signatures document what can go wrong.
   - *(Note: existing examples such as `notes_shared` and `guests_api` use `Fail[String]` in `Codec(check)` constructors and would be updated alongside this rule.)*

2. **Primitive obsession at boundaries:**
   - Warn on functions with two or more adjacent `Bool` parameters (e.g. `fn save(force: Bool, notify: Bool)`), where callers can silently swap arguments. Rewrite: a sum type or named options.
   - Warn on public functions with repeated adjacent `String` parameters (e.g. `fn make_book(title: String, subtitle: String)`), suggesting distinct `opaque` domain types (`DocTitle`, `Subtitle`).

3. **Stringly-typed dispatch:**
   - Warn on `if x == "a" ... else if x == "b"` (or `match` over three or more string literals on a local state such as `State[String]`), suggesting a sum type (`type EditorPanel = Hidden | Details | Session deriving (Eq, Debug, Codec)`).

4. **Complexity and nesting nudges:**
   - Warn when a function exceeds a clear nesting depth or line budget, encouraging extraction into small, semantic helpers.

5. **Unnecessary `let mut`:**
   - Warn when a `let mut` binding is never reassigned.
   - Warn on trivial accumulator loops (`let mut out = []; for x in xs { out = out.push(...) }`) that express a direct `map`, `filter`, or `fold`.

**Scope:** Small to medium per check (each is an isolated AST/Core pass with clear diagnostics and conformance tests).

---

## 2. Effect-Constrained `[layers]` in `asterion.toml`

Extend `[PKG-09]` so a layer can declare not only which other layers and packages it may import, but also **which effects are allowed inside it**:

```toml
[layers]
domain = { modules = ["domain"], effects = [] }
adapters = { modules = ["adapters"], uses = ["domain"], effects = ["Files", "Processes", "Http"] }
web = { modules = ["web"], uses = ["domain", "adapters"] }
```

- `effects = []` makes "pure core, thin effect shell" a **compiler-enforced invariant**: no function in `domain` can perform `Files`, `Http`, `Processes`, or `Clock`, even transitively.
- Omitting `effects` leaves the layer unrestricted (backward compatible with existing `[layers]`).
- Built-in control/value effects such as `Fail[...]` (or pure local handlers) should be considered carefully: e.g. `effects = ["Fail"]` vs treating `Fail` as pure unless excluded.

**Scope:** Small–medium (manifest parsing in `asterion-cli` + one effect-row check pass in `asterion-check` per module's layer).

---

## 3. Typed Project Lints (`[TOL-01]`–`[TOL-03]`) and Structural Budgets

Bring the guardrails Asterion enforces on itself (`xtask check`) to every Asterion workspace:

- **Typed pattern lints** (`[[lint]]` in `asterion.toml`, already sketched in `design/later/tools.md`):
  - Pattern matching on resolved Asterion expressions with `$name` placeholders, `where` type constraints, custom messages, optional `fix` suggestions for the LSP, and `except` module lists.
- **Structural budgets** in `asterion.toml`:
  - Optional `[limits]` such as `max_file_lines = 400`, `max_fn_lines = 60`, `max_nesting = 4`, checked by `asterion check` and shown in the editor.

**Scope:** Structural budgets are small (one pass over parsed syntax trees); full typed pattern lints (`[TOL-01]`–`[TOL-03]`) with type-checked patterns and LSP quick-fixes are a larger, standalone project.

---

## 4. `std/web/page` `load` with Typed `Fail[X]`

Currently `load(Api.exchange) { ... }` requires `does (Fail[Never], R)`, so read operations that can fail with a domain error (`does Fail[ScriptoriumError]`) cannot be used directly with `load`. Apps must either hide failures or wrap every read return type in a bespoke `Outcome[T]` sum type while mutations still use `does Fail[Error]`.

**Direction:**
- Allow `load` (or a sibling `load_checked` / generalized `Load[T, X]`) to accept `Calls[T, X, R]` where `X: Codec + Display`.
- Surface `Problem[X]` (`Failed(X) | OnTheWay(CallProblem)`) in `Load` and `show`, so read and write operations on a `Remote` effect share the exact same `does Fail[AppError]` style with no boilerplate wrapper type.

**Scope:** Small–medium (`stdlib/src/web/page/data.ast`, `inner/effects.ast`, `inner/loading.ast`, `visit` tests, and `cargo xtask codegen`).
