# 02 — Modules, Visibility & Opaque Types

## 1. File-to-Module Mapping
- **[MOD-01]** Each `.ast` source file defines exactly one module; the module path is derived from the file path relative to the package source root (e.g., `src/domain/order.ast` maps to `domain/order`).
- **[MOD-02]** Nested inline `module { ... }` blocks inside a file are NOT permitted in v1; file boundaries are module boundaries.
- **[MOD-03]** Test files MAY live alongside source files (e.g., `order_test.ast`) or in a dedicated `tests/` directory; test modules MAY import internal (`pub(pkg)`) or public items per `[MOD-10]`.

## 2. Acyclic Dependency Graph
- **[MOD-04]** Module imports SHALL form a directed acyclic graph (DAG) across the entire workspace.
- **[MOD-05]** If module `A` transitively imports module `A`, the compiler SHALL reject the build and emit the full cycle path (e.g., `order -> billing -> user -> order`).
- **[MOD-06]** Mutually recursive types or functions SHALL be defined within the same module.

## 3. Imports & Resolution
- **[MOD-07]** All `import` declarations SHALL appear at the top of the file before any other declarations.
- **[MOD-08]** Imports are qualified by default (`import domain/order` binds `order`); selective unqualified imports (`import domain/order.{Order, confirm}`) and aliases (`import domain/order as ord`) are permitted.
- **[MOD-09]** Wildcard imports (`import domain/order.*`) are NOT permitted; every unqualified symbol in scope SHALL be explicitly named.

## 4. Visibility
- **[MOD-10]** All top-level declarations (`fn`, `type`, `trait`, `effect`, `let`) are module-private by default.
- **[MOD-11]** Visibility modifiers:
  - *(none)*: visible only within the declaring module.
  - `pub(pkg)`: visible to all modules within the same package (including package tests), hidden from external packages.
  - `pub`: visible to all modules and external packages.
- **[MOD-12]** A public (`pub`) function signature, type definition, trait, or effect SHALL NOT expose a module-private type in its public interface ("no private-in-public").

## 5. Opaque Types
- **[MOD-13]** An opaque type is declared with `pub opaque type Name = UnderlyingType` (or `pub(pkg) opaque type ...`).
- **[MOD-14]** Outside the declaring module, an opaque type is nominal: its name is visible, but its constructor, fields, variants, and underlying representation are private and inaccessible.
- **[MOD-15]** Inside the declaring module, code MAY construct, destructure, and access the underlying representation of the opaque type directly.
- **[MOD-16]** At runtime, an opaque type wrapping a single underlying type SHALL have zero representation overhead (erased to the underlying layout).
- **[MOD-17]** An opaque type MAY selectively forward trait implementations from its underlying type via `deriving (Trait1, Trait2)`, provided the underlying type implements those traits.
- **[MOD-18]** Opaque types SHALL NOT implicitly coerce to or from their underlying type across module boundaries.

## 6. Prelude
- **[MOD-19]** A minimal standard prelude is implicitly imported into every module, containing only core primitives, `Option`, `Result`, `List`, `Array`, `Slice`, `String`, `Unit`, `Never`, and core traits (`Eq`, `Ord`, `Hash`, `Debug`, `Codec`).
- **[MOD-20]** No I/O, clock, randomness, or environment effects SHALL exist in the prelude or as ambient globals.
