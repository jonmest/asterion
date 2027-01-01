# Building a Local Writing App in Asterion

Notes from building **Scriptorium**, a local prose studio (native service + browser page) with Markdown and YAML files on disk, Git snapshots with word-level diffs, a relation graph, a continuous manuscript view, and a CodeMirror 6 + Vim editor.

## What worked well

- **A shared effect as the API (`deriving (Remote)`):** Defining the client–server boundary as one effect in a shared package was the strongest part of the experience. When document kinds, editorial statuses, and diff spans were changed from plain strings to sum types (`DocKind`, `DocStatus`, `DiffKind`), `asterion check` immediately caught every place in both the native service and the browser page that needed updating. There was no hand-written HTTP glue or schema drift.
- **Pure core with thin effect shells:** Effects made the boundary between pure logic and outside work clear and hard to blur. Markdown frontmatter parsing, word-level diffing, and graph projection stayed completely pure (and fast to test with `asterion test`), while the `Files` and `Processes` adapters stayed thin and small.
- **Clear compiler messages:** Every error encountered (`GRM-13`, `TYP-40`, `EFF-06`, `EFF-07`, `EXP-50`) explained the reason in plain words and showed how to fix it.
- **Fast builds and a cohesive library:** `std/encoding/yaml`, `std/system/files`, `std/system/processes`, `std/net/http/static`, and `std/web/page` fit together with consistent names, and `asterion build` produced both the browser script and a single static Linux program in a few seconds.

## Friction points

1. **Stateful JavaScript widgets inside `std/web/page` (biggest gap):**
   - `std/web/page` works cleanly for forms, drawers, tables, and server-backed views, but `Action` does not allow `IO` (`extern "js"`), and there is no built-in way to mount a custom DOM widget (such as CodeMirror 6 or an interactive SVG/Canvas graph) whose own DOM state must survive redraws.
   - Workaround required: rendering hidden DOM elements (`data-*` attributes and a hidden `<textarea>`) and running a JavaScript sync loop to position and update the editor and graph outside `#app`.
   - A first-class foreign-element or mount hook in `std/web/page` (passing a DOM node, props, and a callback into `Action`) would remove this friction for any rich editor, chart, map, or canvas.

2. **Extra static files in `[app]` builds:**
   - `asterion build` copies `index.html` and `dist/main.js` into `dist/page/`, but does not copy sibling static files such as fonts (`.woff2`) or prebuilt JavaScript bundles.
   - Workaround required: keeping fonts and the bundled editor script in a separate `assets/` folder and mounting an extra `static.files("/assets", ...)` route in the service.
   - Supporting a `public/` or `assets/` folder that `asterion build` and `asterion dev` copy/serve alongside `index.html` would make self-contained apps much simpler.

3. **No initial load hook in `std/web/page`:**
   - There is no direct "when this data finishes loading, select the first item" hook in `std/web/page`. Auto-opening the first chapter on startup was not obvious without extra plumbing, so the initial screen fell back to a list of folios to click.

4. **Small ergonomics in UI and handler code:**
   - `EFF-06`: Calling `state.get()` inside an `ask(...) { ... }` block is rejected because `get()` uses `Reading`, so every event handler has to hoist `let value = state.get()` above `ask`. This makes sense semantically, but adds boilerplate in form handlers.
   - `GRM-13`: Writing `match attempt { ... } {` or `if let Ok(x) = attempt { ... } {` is a syntax error without binding `let res = attempt { ... }` first, which tripped up early backend code repeatedly.

## Hosted Direction & Client Outbox

Running Scriptorium as a personal hosted web app (one static Linux service + browser studio, optionally synced with GitHub) fits Asterion well — it avoids desktop OS packaging while using `std/web/oauth`, `std/web/sessions`, and `std/database/sqlite` or disk-backed Markdown + Git.

For prose reliability on a hosted app, a client-side **dirty-draft outbox** in `localStorage` (or `IndexedDB` later) with optimistic revision checks (`base_rev`) gives local-first safety without CRDT complexity:

1. Edits write locally first (debounced) to an outbox keyed by `(vault, path)` with `base_rev`, `payload`, and `edited_at`.
2. A background flush sends dirty entries to the service and clears an entry only if `edited_at` did not advance while the request was in flight.
3. Offline failures leave entries queued, show a quiet `unsynced` status, and retry on backoff and on the browser `online` event.
4. Revision conflicts never overwrite silently; they open in the word-level prose diff view for reconciliation.

## Candidate Asterion Improvements Surfaced by Scriptorium

1. **Declarative foreign host in `std/web/page` (`foreign_element` + `on_event`):** **Implemented** (`[PRG-204]`, `[PRG-212]`, `[PRG-213]`). Keeps `Action` free of `IO` and testable via `visit.send_event`, while leaving the element's DOM children untouched for custom elements, editors, or canvases.
2. **Static assets in `[app]` workspaces:** **Already supported** via `assets = [...]` under `[app]` in `asterion.toml`.
3. **Startup / appear hook in `std/web/page`:** **Already supported** via `on_appear { ... }`.
4. **Browser connectivity (`is_online`):** **Implemented** (`[PRG-202]`, `[PRG-213]`). Readable in both `View` and `Action`, listens to browser `online`/`offline` events, and testable via `visit.set_online`.
5. **Lifecycle hooks (`on_change`, `on_disappear`, `is_visible`, `warn_before_leave`):** **Implemented** (`[PRG-202]`, `[PRG-204]`, `[PRG-208]`, `[PRG-213]`), all testable in `visit`.
6. **Typed `Fail[X]` in `std/web/page` `load`:** Currently `load(Api.exchange) { ... }` requires `Fail[Never]`, forcing read operations that can fail with a domain error to wrap results in a bespoke `Outcome[T]` ADT while write operations use `does Fail[Error]`. Letting `load` accept `Fail[X]` (`X: Codec + Display`) would remove this asymmetry.
7. **Opinionated craft & architecture checks:**
   - Warn on `Fail[String]` everywhere (since Asterion intentionally has no global warning suppression per `[ARC-21]`, this nudges directly toward typed error ADTs).
   - Effect-constrained `[layers]` in `asterion.toml` (e.g. `domain = { modules = ["domain"], effects = [] }`) so pure cores are compiler-enforced.
   - Typed project lints (`[TOL-01]`–`[TOL-03]`), structural budgets (`max_file_lines`, `max_fn_lines`), and nudges against stringly-typed dispatch / unnecessary `let mut`.

## Summary

For the **service, shared API, and pure domain logic**, Asterion felt fast, clean, and trustworthy. For the **browser side**, `std/web/page` is a great fit for restrained, server-backed interfaces, while applications centered on a rich interactive surface (like a prose editor or graph canvas) would benefit most from a clean foreign-widget mount hook and built-in static asset handling in `[app]` workspaces.
