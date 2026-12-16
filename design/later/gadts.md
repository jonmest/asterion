# GADTs: Variants With Their Own Result Type

**What:** Sum types whose variants say which type they belong to, so that fewer wrong values can be built.

**Why later:** `match` and generic functions have to run first.

**Come back when:** Both work in JavaScript. `decisions/0012-types-of-variants.md` gives the order and the reasons.

## Example
```text
type Expr[T] =
  | Number(i32) -> Expr[i32]
  | Less(Expr[i32], Expr[i32]) -> Expr[Bool]
  | If(Expr[Bool], Expr[T], Expr[T])
  | Pair[A, B](Expr[A], Expr[B]) -> Expr[(A, B)]
  | First[B](Expr[(T, B)])

fn eval[T](expr: Expr[T]) -> T {
  match expr {
    Number(n) => n
    Less(a, b) => eval(a) < eval(b)
    If(test, a, b) => if eval(test) { eval(a) } else { eval(b) }
    Pair(a, b) => (eval(a), eval(b))
    First(pair) => eval(pair).0
  }
}
```

`Less(Number(1), Less(Number(1), Number(2)))` is a compile-time error.

## Draft
These get IDs when they become part of the language.

- A variant may name its result type after `->`. It has to be the declared type, with any type arguments. Without one, the variant belongs to every type argument, as today.
- A variant may declare type parameters of its own, as in `First[B]`.
- A type parameter of a variant that does not appear in its result type is **hidden**. It may have bounds, as in `Item[A: Display](A)`.
- In an arm of a `match`, the checker uses what the variant says. In the arm for `Number`, `T` is `i32`.
- A hidden type cannot leave its arm, neither in the result nor in a variable from outside.
- If an arm needs such knowledge about a type, the type of the whole `match` has to be known.
- Variants that cannot occur may be left out. A `match` on an `Expr[Bool]` needs no arm for `Number`.

## Rules It Touches
| Rule | What changes |
|---|---|
| `[TYP-10]` | Variants can have a result type and type parameters |
| `[EXP-15]` | Only variants that can occur have to be covered |
| `[TYP-25]` | `deriving` is not possible if a type is hidden, except where its bounds are enough |
| `[TYP-31]` | Copies are no longer required |
| `[TYP-32]` | With a shared version, types without end may not need to be forbidden |
| `[TYP-33]` | Hidden types with bounds cover much of what trait objects are for |
