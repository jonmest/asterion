# Guards on Handler Clauses

**What:** A clause of a handler with a guard, as an arm of `match` has one (`[EXP-14]`), and so several clauses for one operation.

**Why later:** Proposed by Claude, not accepted. It is a second way to write what `match` in a clause already says, and building it touches the parser, the formatter, the check of clauses (`[EFF-39]`), the check that patterns cover every value (`[EXP-15]`), the checks of `resume` and of modes, and both lowerings of handlers: well over 200 lines for one program that wanted it.

**Come back when:** More programs write a clause whose whole body is a `match` or an `if` on its arguments, or when the language server can show both forms, so that the cost is in one place.

## The problem
The order service of `examples/orders` refuses an order of no items. Its handler of `Orders` wanted to say so in the clause, which does not parse today:
```text
handle body() {
  Orders.place(_, count) if count < 1 => Fail.raise(NoCount)
  Orders.place(item, count) => resume(try place(item, count))
  Orders.placed() => resume(Book.all())
}
```
Today, this is an error at `if` (`[GRM-21]`), and the second clause is an error of `[EFF-39]`. The program writes the check in the function that the clause calls, `if count < 1 { Fail.raise(NoCount) }`, or a `match` in the clause.

## What a guard would mean
Two meanings were weighed:
- **(a) The clauses of one operation are the arms of one `match` (chosen).** They are tried in their order, with the arguments as the value, and the first whose patterns fit and whose guard is `true` runs. Together they SHALL cover every value of the arguments, as the arms of a `match` do (`[EXP-15]`), so an operation that the handler names is always handled by it.
- **(b) A clause that does not fit lets the operation go to the handler further out.** Rejected: the type of the `handle` removes the effect from the row of its body (`[EFF-11]`), so an operation that might go further out would leave it there, and the row would depend on values. It would also be a second way to forward an operation, which a clause already does by performing it (`[EFF-12]`).

## Proposed rule
In `design/spec/04-effects.md`, `[EFF-39]` would read:

> A `handle` expression SHALL have at least one clause for every operation of each effect it handles. The clauses of one operation SHALL follow each other. They are the arms of one `match` on the arguments: each MAY have patterns that do not fit every value, and a guard, `Eff.op(a, b) if condition => ...`, and they are tried in their order (`[EXP-12]`, `[EXP-14]`). Together they SHALL cover every value of the arguments (`[EXP-15]`). A missing operation, clauses of one operation with another clause between them, and clauses that do not cover every value are compile-time errors.

`Eff.op(a, b) if g => body` with the clause after it `Eff.op(c, d) => rest` means `Eff.op(x, y) => match (x, y) { (a, b) if g => body, (c, d) => rest }`, so `resume` is called in the clause as before (`[EFF-14]`), and nothing new reaches the lowering if the compiler writes it so before checking.

## What it touches
- `[GRM-21]` and the grammar of a clause: an optional `if` and an expression before `=>`, as `match_arm` has.
- `[EFF-39]`: one clause becomes a group of clauses; the message for a repeated clause becomes one for a group with another clause in between.
- `[EXP-04]`: a pattern in a clause no longer has to fit every value, as long as the group covers them.
- The formatter, which keeps a guard on the line of its clause, and the language server, which shows the clauses of one operation together.
