# `asterion-span`

`asterion-span` holds the small types that every compiler crate shares: places in source files,
names, stable IDs for declarations and nodes, arenas, hash collections that cannot leak their
order, and work that processors share.

It is not a compiler stage. Other crates use it as their common vocabulary so that positions,
names, and IDs have one meaning everywhere.

## What it provides

- **Source positions.** `SourceFiles` stores file paths and text. A `FileId` names a file, a
  `Span` is a byte range in one file, and `SourceFile::line_column` turns a byte offset into the
  1-based line and character column that people see.
- **Stable places.** `ItemId` names a top-level declaration by its file, its name, and how many
  earlier declarations have the same name. `NodeId` numbers nodes within one declaration,
  starting at `NodeId::ROOT`. `Anchor` is an `ItemId` plus a `NodeId`, so an edit in one
  declaration does not renumber another (PAT-01).
- **Nodes in arenas.** `Arena<T>` stores nodes that refer to each other by `ArenaIndex<T>`.
  Indices are typed, four bytes even in an `Option`, and stay valid because nodes are never
  removed.
- **Interned names.** `SymbolTable` stores each name once and gives it a `Symbol`. Comparing two
  symbols is a cheap integer comparison. A clone has the same symbols and can grow on its own,
  which is how a program starts from the standard library's names.
- **Order-free collections.** `UnorderedMap` and `UnorderedSet` are fast lookups that cannot be
  iterated. Code that needs an order uses a `Vec`, a `BTreeMap`, or sorts first, so hash order
  can never reach the output (STD-10).
- **Work that processors share.** `Cores` says how many of them a step may use, and `Cores::map` gives
  each the next part of the work. What comes back has the order of the parts, so it is the same with
  one processor and with many. `Cores::each` changes the items of a list, and `Cores::both` does two
  different things at once. `Cores::map_after` is for parts that need what was made of others. No other code of the compiler starts threads. Only the command line
  asks the system how many processors there are.

## Heads-up when changing it

- **Symbols have no meaningful order.** Their numbers depend on which name was interned first.
  Sort by the text instead.
- **Do not add iteration to `UnorderedMap` or `UnorderedSet`.** That would let hash order leak
  into diagnostics or generated code. Add a sorted list at the place that needs order.
- **Keep anchors stable.** Anything that renumbers nodes after an unrelated edit breaks the
  promise that a change stays local and invalidates only what depends on it.
- **This crate is below everything else.** It has no knowledge of syntax, types, or diagnostics,
  and other crates rely on it staying that way.

## Tests

The unit tests live next to the code and cover IDs, arena behavior, symbols, and source
positions. From `compiler/`:

```text
cargo nextest run -p asterion-span --locked
```
