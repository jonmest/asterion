# 0117 — Handlers Are Arguments

**Date:** 2026-12-31

**Status:** decided. It is how the native target follows `[EFF-08]` and `[EFF-30]`.

## Context
A function got the handlers of its effects as one object, with a key and a handler for each. Each operation searched it for the text of its effect. That cost 10 to 27 ns, and more if the effect has a type parameter: then the text was put together first. Two counts came with each search, which all tasks share if they use the handler together.

Where one function makes a handler and performs the operation, decision 0109 leaves the search out. But clean code is made of functions, and a format such as JSON handles what the `encode` of any type performs, far away and through a trait.

## Choice
**A function gets the handler of an effect as an argument of its own, if its type names the effect and its code needs it.** An operation is then one call through an address.

- **Which functions.** Those that perform an operation of the effect, or call a function that gets its handler. The lowering finds this for the whole program (`effects/direct.rs`). A function of a trait gets a handler if one of its implementations needs it, because a call through a type parameter does not know which one it reaches.
- **No counts.** A handler lives longer than the code that it handles. This was so before for the object of handlers. So the argument is borrowed, and so is what a clause captures.
- **A lookup gives no new reference either.** What it finds is a part of the object of handlers, and counts as a field
  that is read: it is borrowed for as long as the function has that object. The list of the functions of the runtime
  library says so with `Lent`, so a start program that still counts does not fit.
- **By position, not by name.** `State[T]` in a generic function is an argument like any other. Nobody needs the text of `T` for it.
- **Closures and functions as values get only the object.** Whoever calls one may see its effects as a part of a row variable, `fn() -> T does E`, and does not know which they are. So they look up each handler, once for each call of theirs, and before a loop.

What stays in the object: the handlers that a row variable stands for, which no code performs before a function names them; and effects with a row inside, as `Keep[Job[E]]`.

A function looks a handler up itself where its callers could not say which is which: if a trait or an implementation has two versions of one effect, and if a function ends with a call of itself with other types, whose next round is in the same loop.

## How we know that it is right
With the handler of another effect, an operation would call other code with other arguments. So each local in MIR that has a handler says of which effect it is, and the check of MIR (`[ARC-19]`) compares both sides of each call, each lookup, what a clause captures, and which clause an operation takes. For a call through a trait, the program lists the handlers that all implementations of the function get.

It also refuses a handler that goes where it could live on after its `handle`: into an ordinary object, an array, a result, or a closure that is no clause.

It cannot see whether `T` in two texts is the same: `State[T]` fits `State[i32]` and `State[String]`, which do not fit each other.

## What we looked at
- **Every handler as an argument, for each effect in the type.** Simpler, but functions get what they never use.
- **A fixed place for each handler in the object**, as Koka does. It needs a new object wherever a function has fewer effects than its caller, and most calls are of this kind.
- **Handlers as arguments of closures.** The two sides do not agree on which effects have a name.
- **The handler of `Fail` as an argument.** Its operation never comes back, so a caller that would have to look it up
  passed zero, and the code that raised the failure looked it up then.
- **A closure in two parts:** a small one that looks the handlers up, and the code, which gets them as arguments. The
  small one comes to the call where the closure is known.

We built the last two and measured them together, in instructions for one round. They gained nothing, so they were left
out. A new attempt needs a new idea. Decision 0120 had one for closures: they have two parts since nobody makes an object
of handlers that no code reads.

| Program | Without | With both |
|---|---|---|
| A `?` | 371 | 395 |
| `Fail.raise` through three functions | 1,511 | 1,533 |
| A format with `object { .. }` | 200.9 | 199.8 |
| Native code of the example `exchange` | 250,055 | 253,751 |
