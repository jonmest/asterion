# 12 — Packages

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
- **[PKG-07]** A program contains exactly one version of each package, so a type is never incompatible with itself. If dependencies need versions that cannot be combined, the build fails and explains which packages disagree.
- **[PKG-08]** `asterion.lock` records the exact version and content hash of every package. Builds use it unchanged; only `asterion update` changes it. A package whose content does not match its hash is rejected.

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
