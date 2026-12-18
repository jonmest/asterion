# 11 — Packages

## 1. Importing from Packages
- **[PKG-05]** The first part of an import path may be the name of a dependency. `import postgres/pool` is the module `src/pool.ast` of `postgres`, and `import postgres` is its `src/lib.ast`. `std` is the standard library and always available. A dependency and a top-level module with the same name are a compile-time error.
- **[PKG-06]** Only `pub` declarations can be imported from another package, and only from packages listed as dependencies. Dependencies of dependencies are not available. The tests of a dependency do not run with the tests of the package that uses it.
