# Plan

The goal is to find out soon whether the language is good. That takes programs, not more rules.

## Done
1. Core and JavaScript, and `asterion test`. The first tests run.
2. Records, `match`, closures, and patterns for lists. Programs with their own types run.
3. Basic effects, and `asterion run` with `Console`. The idea that makes Asterion different can be tried.

`effects.md` says which effects there are, and what is missing.

## Next
Each step ends with something to try.

| Step | Result |
|---|---|
| 4. Loops, arrays, text with `${...}`, traits | Programs of a few hundred lines |
| 5. The cart page of `examples/shop_frontend`, without a server | It runs in the browser. We learn what is annoying, and change it |

Step 4 has these parts, in this order:

| Part | What works afterwards | Status |
|---|---|---|
| 1. Traits | `trait`, `impl`, `[T: Show]`, functions with a body in a trait, `trait Ord: Eq` | done |
| 2. Standard traits | `==`, `<`, and `+` on all types that implement them, `==` for text, and `deriving (Eq, Ord, Debug)` | done |
| 3. Text | `"${order}"`, ordering text, functions such as `i32.parse`, and every failure with `Display` can leave `main` | `i32.parse` and other functions for text are missing |
| 4. Variables and loops | `let mut`, assignments, `while`, `while let`, `break`, `continue`, `return`, and `let` outside of functions | |
| 5. Arrays | `[1, 2]`, `items[i]`, `items[i] = x`, `map`, `filter` | |
| 6. `for` | Ranges, arrays, lists, and all types with `Iter` | |
| 7. `Map` and `Set` | Both, written in Asterion | |

## Deferred
Step 4 leaves these out. Those with a rule are part of the language. `effects.md` has its own list for effects.

| What | Rules | Until |
|---|---|---|
| Floating-point numbers | `TYP-02`, `TYP-47` | A program needs them |
| `Char` | `TYP-03` | A program needs them |
| `deriving` for other traits on opaque types, such as `opaque type Id = i32 deriving (Show)` | `MOD-17` | A program needs them. `Eq`, `Ord`, `Debug`, and `Display` work |
| Templates with a tag, such as `sql"..."` | `EXP-29` | A program needs them |
| Closures that use a `mut` variable from outside | `MODE-20` | The compiler checks `local`, because such a closure must not be kept |
| Checking `local` and `kept` | `MODE-01` to `MODE-06`, `MODE-17`, `MODE-20`, `MODE-25`, `MODE-36`, `MODE-41` | After step 4 |
| Functions inside of functions | No rule yet | A program needs them. Closures do most of their work |

Step 5 needs three more things:

| Part | What works afterwards |
|---|---|
| Calling JavaScript | Asterion code can use functions of the browser (`later/foreign-code.md`) |
| Output for the browser | A page can load the program. Until then, programs run only in Node |
| A small `ui` library | Pure `update` and `view` functions, which show a page and react to clicks |

The cart is in memory, and paying gives a pretend answer. Packages, JSON, `Decimal`, `async`, and remote calls are not part of this step.

Machine code comes after JavaScript (`decisions/0010-javascript-first.md`).

## Then
We decide from what we learned. `later/` contains ideas that are already worked out. None of them is promised. The trait `Hash` is there as well, because only hash collections need it.
