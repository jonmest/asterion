# 0012 — Variants With Their Own Result Type

**Date:** 2026-12-16
**Status:** Provisional. It can be taken back as described below.

## Context
A sum type cannot say that one of its variants only exists for a certain type. An expression such as "1 + true" can therefore be built, and the code that evaluates it has to handle a case that makes no sense. Languages such as OCaml and Haskell solve this with *GADTs*: sum types whose variants name their own result type.

Some useful variants also contain a *hidden type*, which the type of the value does not show. Machine code then has to handle values without knowing their size in advance. The plan to make a copy of each generic function for every type (`[TYP-31]`) does not allow that.

## Choice
1. Asterion gets GADTs, including hidden types. `../later/gadts.md` describes them.
2. In machine code, a generic function has one shared version, which receives a description of its types: their size, and how to copy and free their values. Copies for single types only make programs faster.

## Order
1. GADTs without hidden types. They need nothing new in machine code.
2. The shared version, for all generic functions. It is slower, but complete.
3. Copies, wherever the types are known. Every test runs with and without them, and has to give the same results.
4. Hidden types. Until then, they are reported as not supported yet, on every target.

## What we did not choose
- **Only copies:** Hidden types would be impossible.
- **The same size for every value,** as in OCaml: This is less work, but large numbers and floats get slower everywhere.

## Costs
- The checker and the check that a `match` is complete become more complicated.
- Code that uses hidden types is slower.
- Machine code needs two ways to compile a generic function.

## Reconsider if
- Programs without hidden types become slower because of this.
- The shared version and paused functions do not work together in a simple way.
- Error messages about ordinary sum types become harder to understand.

Before step 4, only hidden types have to be given up: GADTs without them still work when every function is copied. After step 4, taking them back breaks programs.
