# Packages

**What:** Dependencies, versions, layers, and what a dependency may do.

**Why later:** Programs first need packages in folders next to each other. The rules for importing from them are in `spec/11-packages.md`. What is here builds on them.

**Come back when:** Programs use packages that they did not write themselves.

## 1. The Manifest
`[PKG-01]` and `[PKG-02]` are in the specification, with a name and dependencies by path. These keys would be added:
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
Versions follow Semantic Versioning. Until then, each of these keys is an error, so that nobody takes a key for a check that is not there.

- **[PKG-03]** Every module of a package SHALL compile for each of its targets. Using a system effect that a target does not provide is an error when the package is checked, not when someone uses it.
- **[PKG-04]** A **workspace** is a directory whose `asterion.toml` lists several packages. They share one lock file and one set of dependency versions.

## 2. Versions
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

## 3. Layers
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

## 4. Trust
- **[PKG-10]** Fetching, checking, or building a package SHALL NOT run any code from it. There are no build scripts or install hooks.
- **[PKG-11]** A package that contains `extern` declarations can do things its effect rows do not show. The program being built SHALL list every such dependency, including indirect ones; otherwise the build fails:
  ```toml
  [trust]
  foreign = ["postgres", "kafka"]
  ```
  The standard library is trusted.
- **[PKG-12]** `asterion audit` lists each dependency with the system effects its public functions use and whether it contains `extern` declarations.

## 5. Sources
- **[PKG-13]** In v1, a dependency comes from a directory (`path`), a Git repository with a fixed commit (`git`, `commit`), or the package registry (a version number). A published version SHALL never change. How the registry itself works is outside this specification, except for `[PKG-16]`.
- **[PKG-16]** **The registry checks every release:** The registry SHALL compare the public declarations of each release that is uploaded with the releases it already has, by the table of `[PKG-14]`, and SHALL refuse a release whose version number is too low. It does the comparison itself, and does not trust the program that uploads. So every package in the registry follows `[PKG-14]`, whichever tool published it.
  - A release is compared with the nearest lower release that has the same first number. What it removes or changes compared to that one needs a new first number.
  - A release that is not the highest one with its first number, such as `1.3.5` after `1.4.0`, is also compared with the nearest higher release in the same way. Otherwise a step from `1.3.5` to `1.4.0` could remove something.
  - The first release of a package, and the first release with a new first number, are not compared.
  - The registry SHALL refuse a release that does not compile for each of its targets (`[PKG-03]`), because it cannot be compared.
  - The check reads and compiles the package, and never runs code from it (`[PKG-10]`).

  The check covers what the compiler sees: declarations, types, and effect rows. A change in behavior with the same signature is not found, and stays with the author.
