# 0003 — Package Versions

**Date:** 2026-12-16

## Context
Two dependencies can need incompatible versions of a third package.

## Options
1. One version of every package. Simple, but one outdated package blocks every update.
2. Any number of versions, as npm allows. Never blocks, but gives confusing errors such as "expected `Date`, found `Date`".
3. Several incompatible versions, as long as no package can see two of them.

## Choice
Option 3 (`[PKG-07]`). Signatures in Asterion show all types and effects, so the compiler can tell exactly what a package sees. Version numbers are checked against the public declarations (`[PKG-14]`), so "compatible" can be trusted.

Since 2026-12-22, a version that does not fit is an error (option 1, `[PKG-07]`), until a real program needs two versions side by side. The rest of option 3 is in `design/later/packages.md`.

## Costs
- Programs can contain the same code twice, which matters most for downloads to the browser.
- A package that shows a dependency's types in its own public declarations still has to move together with its users.

## Effect on the ratchets
This and the other rules added the same day (`[TYP-51]`, `[MOD-27]`, `[PKG-14]`, `[PKG-15]`) raise "rules without a test" by four until they are implemented.

## Reconsider if
Programs often contain many duplicate versions.
