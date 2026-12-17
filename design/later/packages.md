# Packages

**What:** Dependencies, versions, layers, and what a dependency may do.

**Why later:** Step 5 of `plan.md` starts with packages in folders next to each other. Only the rules for those move to the specification then.

**Come back when:** Step 5 starts.

## 1. The Manifest
- **[PKG-01]** A package is a directory with a file `asterion.toml`, and its modules are in `src/`.
  ```toml
  [package]
  name = "shop"
  version = "1.4.0"
  asterion = "1.0"              # language version the code is written for
  targets = ["native"]          # any of: native, browser, node

  [dependencies]
  postgres = "2.1"
  shop_api = { path = "../shop_api" }

  [dev_dependencies]            # only for tests
  fake_clock = "1.0"
  ```
- **[PKG-02]** Package names follow the rules for module names (`[LEX-07]`). Versions follow Semantic Versioning.
- **[PKG-03]** Every module of a package SHALL compile for each of its targets. Using a system effect that a target does not provide is an error when the package is checked, not when someone uses it.
- **[PKG-04]** A **workspace** is a directory whose `asterion.toml` lists several packages. They share one lock file and one set of dependency versions.

## 2. Importing from Packages
- **[PKG-05]** The first part of an import path may be the name of a dependency. `import postgres/pool` is the module `src/pool.ast` of `postgres`, and `import postgres` is its `src/lib.ast`. `std` is the standard library and always available. A dependency and a top-level module with the same name are a compile-time error.
- **[PKG-06]** Only `pub` declarations can be imported from another package, and only from packages listed as dependencies. Dependencies of dependencies are not available.

## 3. Versions
- **[PKG-07]** **One version of everything a package can see:** Versions are compatible if they have the same first number (for `0.x` versions, the same first two). Of compatible versions, a program contains only one. Versions that are not compatible MAY exist side by side, as long as no package can see two of them. Their types, effects, and traits are then unrelated and can never meet.
  - A package **sees** its own dependencies, and any package named in the public declarations of a package it sees. Public declarations include signatures, public types, and trait implementations for public types, but not what an `opaque` type wraps.
  - Packages that contain `extern` declarations SHALL NOT exist in two versions, because foreign code can have global state and names that collide.
  - If these rules cannot be met, the build fails and shows which packages need which version, and where the types appear in public declarations.

  ```text
  shop ─┬─ invoices ── json 1.8    used only inside invoices
        └─ reports ─── json 2.3    used only inside reports: both versions are allowed
  ```
- **[PKG-08]** `asterion.lock` records the exact version and content hash of every package. Builds use it unchanged; only `asterion update` changes it. A package whose content does not match its hash is rejected.
- **[PKG-14]** **Version numbers are checked:** `asterion publish` compares the public declarations with the previous release and determines the smallest version number allowed. The author MAY choose a higher one, for example when behavior changes, but not a lower one. `asterion publish --check` only reports the result and the reasons.

  | Change | Number |
  |---|---|
  | Removing or changing a public declaration, including any change to an effect row | first |
  | Adding a variant, a field of a record that is not `opaque`, an effect operation, or a trait function without a default | first |
  | Containing `extern` declarations for the first time, dropping a target, or requiring a newer language version | first |
  | Moving to an incompatible version of a dependency that appears in public declarations | first |
  | Adding a public declaration | second |
  | Everything else | third |

  A change that the compiler cannot show to be harmless counts as a change of the first number. In `0.x` versions, the second number takes the place of the first, and the third that of the second.
- **[PKG-15]** **Updates explain themselves:** `asterion update` moves dependencies to the newest compatible versions and shows for each what was added, whether new functions use system effects that the package did not use before, and whether new `extern` declarations appeared:
  ```text
  postgres 2.1.0 → 2.2.0    3 new functions, no new effects
  kafka    1.4.2 → 1.5.0    1 new function, which uses Net for the first time
  json     1.8.3            2.0.0 is available: 2 breaking changes (asterion update json@2)
  ```
  It compares the versions itself instead of trusting the version number, and rejects a release that breaks `[PKG-14]`.

## 4. Layers
- **[PKG-09]** A package MAY declare layers. The compiler then rejects imports that cross them in the wrong direction, so the intended architecture cannot erode:
  ```toml
  [layers]
  domain = { modules = ["domain"], uses = [], packages = ["shop_api"] }
  app = { modules = ["app"], uses = ["domain"] }
  adapters = { modules = ["adapters"], uses = ["domain", "app"], foreign = true }
  ```
  - A name in `modules` covers that module and everything below it. Every module except `main`, `lib`, and test files SHALL be in exactly one layer.
  - A module may import from its own layer and the layers listed in `uses`. `main`, `lib`, and test files may import from all of them.
  - `packages` lists the dependencies a layer may import, besides the standard library. Without it, all are allowed.
  - Only layers with `foreign = true` may contain `extern` declarations.

## 5. Trust
- **[PKG-10]** Fetching, checking, or building a package SHALL NOT run any code from it. There are no build scripts or install hooks.
- **[PKG-11]** A package that contains `extern` declarations can do things its effect rows do not show. The program being built SHALL list every such dependency, including indirect ones; otherwise the build fails:
  ```toml
  [trust]
  foreign = ["postgres", "kafka"]
  ```
  The standard library is trusted.
- **[PKG-12]** `asterion audit` lists each dependency with the system effects its public functions use and whether it contains `extern` declarations.

## 6. Sources
- **[PKG-13]** In v1, a dependency comes from a directory (`path`), a Git repository with a fixed commit (`git`, `commit`), or the package registry (a version number). A published version SHALL never change. How the registry itself works is outside this specification.
