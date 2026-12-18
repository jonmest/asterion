# 11 — Packages

## 1. The File of a Package
- **[PKG-01]** A package is a directory with a file `asterion.toml`, and its modules are in `src/`.
  ```toml
  [package]
  name = "shop"

  [dependencies]
  shop_api = { path = "../shop_api" }
  ```
  A path is relative to the directory of the file. The name of a dependency SHALL be the `name` of the package at its path. A directory without `asterion.toml` is a package without a name and without dependencies. A package that is reached by two paths is one package. Two different packages with the same name in one program are an error, and so are packages that depend on each other in a circle. Every other key in the file is an error.
- **[PKG-02]** Package names follow the rules for module names (`[LEX-07]`). `std` is not a name for a package.

## 2. Importing from Packages
- **[PKG-05]** The first part of an import path may be the name of a dependency. `import postgres/pool` is the module `src/pool.ast` of `postgres`, and `import postgres` is its `src/lib.ast`. `std` is the standard library and always available. A dependency and a top-level module with the same name are a compile-time error.
- **[PKG-06]** Only `pub` declarations can be imported from another package, and only from packages listed as dependencies. Dependencies of dependencies are not available. The tests of a dependency do not run with the tests of the package that uses it.
