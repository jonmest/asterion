# Packages

**What:** Dependencies, versions, layers, and what a dependency may do.

**Why later:** Programs first need packages in folders next to each other. The rules for importing from them are in `spec/11-packages.md`. What is here builds on them.

**Come back when:** Programs use packages that they did not write themselves.

## 1. The Manifest
`[PKG-01]` and `[PKG-02]` are in the specification, with a name, a version, and dependencies by path or from Git, by version or by commit. These keys would be added:
```toml
[package]
name = "shop"
asterion = "1.0"              # language version the code is written for
targets = ["native"]          # any of: native, browser, node

[dependencies]
postgres = "2.1"              # from the registry
```
Until then, each of these keys is an error, so that nobody takes a key for a check that is not there.

- **[PKG-03]** Every module of a package SHALL compile for each of its targets. Using a system effect that a target does not provide is an error when the package is checked, not when someone uses it.

## 2. Versions
`[PKG-07]`, `[PKG-08]`, `[PKG-14]`, `[PKG-15]`, `[PKG-17]`, and `[PKG-25]` are in the specification: one version of each package in a program, the lock file, the numbers that a change needs, `asterion update`, and `asterion publish`.

- **Versions side by side:** Two versions that are not compatible are an error today (`[PKG-07]`). They could exist side by side in one program, as long as no package can see both. Their types, effects, and traits are then unrelated and can never meet. Today, the compiler, `[trust]`, `asterion.lock`, and the folders of foreign code all know a package by its name alone.
  - A package **sees** its own dependencies, and any package named in the public declarations of a package it sees. Public declarations include signatures, public types, and trait implementations for public types, but not what an `opaque` type wraps.
  - Packages that contain `extern` declarations SHALL NOT exist in two versions, because foreign code can have global state and names that collide.
  - If these rules cannot be met, the build fails, and also shows where the types appear in public declarations.

  ```text
  shop ─┬─ invoices ── json 1.8    used only inside invoices
        └─ reports ─── json 2.3    used only inside reports: both versions are allowed
  ```
- **More that needs a new number:** With targets and versions of the language, this row would be added to the table of `[PKG-14]`:

  | Change | Number |
  |---|---|
  | Dropping a target, or requiring a newer language version | first |

## 3. Layers
`[PKG-09]` is in the specification.

## 4. Trust
`[PKG-10]`, `[PKG-11]`, and `[PKG-12]` are in the specification: nothing from a package runs when it is fetched or built, a program lists the dependencies whose foreign code it trusts, and `asterion audit` shows what each dependency can do.

## 5. Sources
- **The registry:** `[PKG-13]` is in the specification for directories and Git repositories, whose Git tags are versions. The package registry would be one more place for versions, with the same rules for choosing one. A published version SHALL never change. How the registry itself works is outside this specification, except for `[PKG-16]`.
- **[PKG-16]** **The registry checks every release:** The registry SHALL compare the public declarations of each release that is uploaded with the releases it already has, by the table of `[PKG-14]`, and SHALL refuse a release whose version number is too low. It does the comparison itself, and does not trust the program that uploads. So every package in the registry follows `[PKG-14]`, whichever tool published it.
  - A release is compared with the nearest lower release that has the same first number. What it removes or changes compared to that one needs a new first number.
  - A release that is not the highest one with its first number, such as `1.3.5` after `1.4.0`, is also compared with the nearest higher release in the same way. Otherwise a step from `1.3.5` to `1.4.0` could remove something.
  - The first release of a package, and the first release with a new first number, are not compared.
  - The registry SHALL refuse a release that does not compile for each of its targets (`[PKG-03]`), because it cannot be compared.
  - The check reads and compiles the package, and never runs code from it (`[PKG-10]`).

  The check covers what the compiler sees: declarations, types, and effect rows. A change in behavior with the same signature is not found, and stays with the author.
