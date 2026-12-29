# 0062 — Pages in the Library

**Date:** 2026-12-22

**Status:** decided. The library for pages was the package `examples/ui`. It is now `std/page` and the modules below it. What components are and why is in [0028](0028-components.md).

**Later:** the library is `std/web/page` now, written anew ([0086](0086-one-module-for-pages.md)). `Intent` is gone.

## Context
A page needed `ui` as a dependency with a path into a copy of this repository, and a line under `[trust]`, because `ui` had JavaScript of its own. `asterion new --page` could not use it. A person who tried it said that a page without it is not what "batteries included" promises.

Pages were also not good enough to be kept: they heard clicks and typing and nothing else. So the forms came first, and the move after them.

## Decided
- **`std/page`, and not `std/ui`.** It makes web pages: a browser draws them, and a service and a test write them as HTML. `ui` would promise windows of the desktop. Everything around it says page already: `Page`, `asterion new --page`, and the rules. The effect of the words of intent is `Intent` and no longer `Ui`.
- **`Browser` is a system effect.** What the page needs of the browser is one effect with nine operations, whose JavaScript is a part of the runtime like that of `Http`. So a page declares no foreign code, needs no trust, and is one file, and `asterion build` says `Browser` where it said `IO`. Foreign code of the library in files next to the page was the other way: each command that writes, runs, or hashes foreign code would have had a special case for the library.
- **The code of an event has a closed list of effects.** To what it had come `Async`, `Clock`, and `Random`. An open list would put a type parameter into `View`, `Action`, and every function of a page.
- **`stored(name, first)` in place of an effect `Storage`.** What the browser keeps is a state, as what the address keeps is one with `query`. An effect with `get` and `set` would be for the code of events only, so a page could not show what it kept until somebody pressed something, and it would be a second way beside `state`. A state also has its type, and follows the other tabs.
- **`start` runs code beside an event.** Without it, a button would be busy for as long as its message is shown.
- **A key and a leaving focus are events of the element around them**, wherever they stand in it. As attributes before the first child, they could not be in a `section`, whose title comes first.
- **A field has one name for people and for tests**, its label. The class that tests used to find a field is gone.
- **What ended is said on the page.** An event of the window, `asterion-ended`, carries the panic, so that `asterion dev`, the page, and code of the app can each show it without knowing each other.

## What it costs
- The library changes only with the compiler.
- `asterion` has 3,900 more lines of the library to read for a page, and none for another program, because only the modules that a program reaches are prepared.
- The page of `examples/counter` has 236 kB of JavaScript, 48 kB with gzip.

## Not built
- Drawing only what changed. The page already draws less than before: a start and a read of an event draw nothing.
- Pages in one test with the streams of the real service, and a helper that shows a change before the service has answered. One program needed each.
- JavaScript of an app from the code of an event, until three apps need it.
