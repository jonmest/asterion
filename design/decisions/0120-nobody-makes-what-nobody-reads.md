# 0120 — Nobody Makes What Nobody Reads

**Date:** 2026-12-31

**Status:** decided. It goes on from decisions 0109 and 0117, and is only about the native target.

## Context
Decision 0109 takes out objects that one function makes and opens. But clean code is made of many functions, and each has to pass on what it gets. It does not know whether the function that it calls reads it.

The usual form of a format shows it: `object { field("id", self.id) }`. The block is a closure, and `object` runs it between two operations. Each such block made the closure and two objects of handlers, and looked one handler up. It took 195 instructions for each operation. The same code without the block took 80.

## Choice
Three rules about whole programs. None knows a name of the library.

1. **A value that nobody reads is not made** (`unread.rs` of `asterion-mir-simplify`). The simplifier looks at all functions at once. A value is read if code does something else with it than to hand it to a parameter, or into a closure, that nobody reads. A call then passes zero, and the closure captures zero.
2. **A closure has two functions.** The first one is small: it looks up the handlers, and calls the second one with them. It comes to the call where the closure is known.
3. **A function gets the fields of an object in its place** (`opened.rs`), if it reads them before anything else, does nothing else with the object, and some caller makes the object right there.

After this, only the functions that changed get simpler once more, and no code of others comes to them. The new steps take 2.5 % of the processor time of a build of `app_registry` and 2.6 % of one of `exchange`, and their native code gets 2 % to 3 % smaller.

**What is not made cannot change what the program does.** Only what is pure is left out, so no effect and no panic is lost. A panic lists the same calls, because the calls stay. A program for a debugger does not go through the simplifier, and shows everything.

## How we know that it is right
A value that is taken for unread though somebody reads it crashes the program. The first attempt made this mistake in 41 of 160 random programs, and the check of MIR (`[ARC-19]`) saw none of them: it did not look at what a closure captures, or at arguments. So the check got a rule first. It follows each number that code makes, through all functions and closures that pass it on, and refuses a program where one comes to code that reads an object. With the same mistakes put back, it refuses 42 of 160 such programs, and none of the others crashes.

That can be done again: a debug build forgets a value on purpose (`ASTERION_COUNT_SLIP=unread-<number>`). A test does so with each value in turn.

**The rule runs in debug builds of the compiler, and not yet where people use it.** While it was written, it refused right programs three times. Each time, somebody could not have built their program. All tests and random programs use a debug build. If the rule stays quiet through two releases and some ten thousand programs, it goes on for everybody.

The rule says nothing where it is not certain. The class of a local does not tell, because one without counts can hold an object that somebody else keeps; a check that looked at the class refused right programs. And a zero beside a stop signal can come to a variable with an object, where the signal keeps the code from being reached.

## What can come later
**Less time for a build.** Of the 43 ms for `exchange`, 30 go into making 268 of its 2,059 functions simpler once more. Most of them only pass a zero now where they passed a value. For those, it may be enough to look for values that nobody uses any more, and for objects that can be taken apart, before all passes run. Nobody has tried it.

## What we looked at
- **Fields of ordinary objects that nobody reads.** MIR does not say which type an object has, so the compiler cannot tell which reads are of the same field. It belongs to small values without objects.
- **Making the whole program simpler again** after each step. It took 7 to 10 % more time for a build.
- **Only the second rule.** It made programs larger and none faster (decision 0117).
