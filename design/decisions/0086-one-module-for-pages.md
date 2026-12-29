# 0086 - One Module for Pages

**Date:** 2026-12-23

This replaces the library of `0062-pages-in-the-library.md`. What a component is (`0028-components.md`) stays. The rules are `[PRG-200]` to `[PRG-213]`.

## Context
A counter imported five modules, and 23 modules had 255 public names. There were three ways to write an element, two kinds of state, and four modules that no page used. One click drew the page about six times, and each draw made every element again as text, so a click on a page with 1,000 rows took half a second, and with 10,000 rows ten. A field that a service refused needed code in each form, so most forms had none. A `reload` that failed made a list vanish, `link` caught addresses that belong to the service, a row that moved lost the focus, and SVG showed nothing.

## Choice
- **One module, `std/web/page`,** with about 90 names, for everything that a page is written with. `browser`, `server`, and `visit` are for the three places where a page runs. How a page works is in `inner/`, which nobody can import.
- **A field takes a state** and not a value with a function for its change. A state can be a part of another one with `piece`, so a page with one large state has the same fields.
- **A form is a draft of the record that is sent.** Its fields are found by the names of the record, and its text is read with the types of the record, which are what the service reads. So page and service cannot disagree about what is right. The price is that the name of a field is a text: a wrong one is a panic at the first draw, which every test of the page finds, and not an error of the compiler.
- **The code of a button and of a form can fail,** and the page shows the reason. Without it, each form of the examples had a state for its last problem, and half of the buttons threw their failures away.
- **No effect for the design.** `Intent` let a handler decide how a section looks. In all programs only one handler was used. A style sheet does it, as everybody expects. The library draws classes such as `field` and `problem`.
- **All code of a page shares one session, and the page is drawn when nothing else is ready to run.** Before, each event had a copy of the session and wrote back a list of changes, which was the reason for the many draws and for most of the code. The runtime library has a cell for the value that is shared, which only this library uses.
- **A draw gives values, and the browser changes what is different.** Elements are found by their place and items of a list by their keys, and only those that are not in order move. Before, the page was text in between, twice.
- **What a page remembers is kept as JSON,** as before, because one session has states of all types, and the language has no value of any type. The price is that the type of a state needs `Codec`, and that a draw reads a state from JSON. It does so once and keeps the value, because a list asks its state for the same value in each row: without that, a click on a list of 1,000 boxes to tick took a second and a half, and now takes 30 milliseconds. A value that keeps its type would need neither. It would be a change of the language, and no page of today needs it.
- **Going back shows the page as it was, and a link shows it fresh.** Browsers do the same with pages that have no script, and people rely on it.
- **A key that nothing has the focus for is heard by all of the page, but not by the items of a list.** A shortcut has to work after loading, before anybody clicked. `Delete` in a list must not delete a row that nobody chose.
- **A translation goes where the page changes something.** Browsers translate a page by taking its texts out and putting elements of their own there. A page that writes into the texts that were taken out stands still, which people know from other libraries. Finding the element that belongs to a text is a guess, so the page takes away all of them in the element that changes, and the browser translates it again.
- **`problem` of a call speaks to the person.** `CallProblem` had texts for whoever wrote the program, so each page wrote its own. `Debug` has the details.
- **A service gives out its pages with one function.** `server.pages` finds `index.html`, puts the page and its title into it, and answers with 404 where there is no page. Each service had written that itself, and none of them had the 404.

## Not done
- No handlers for the parts of a page that throw: a panic ends the page (`[PRG-94]`).
- No list that draws only the rows that can be seen. A page can draw a part of a list. With 1,000 rows, a click takes about 40 milliseconds until it is seen (0.5 seconds before), and with 10,000 about 300 (10 seconds before). That is three to five times as long as with Preact, which does not make the rows again whose data is the same.
- The script did not get smaller. That of a counter has 58 kB when it is compressed (57 before), and that of the board of projects 85 (74 before), because its forms have checks and reasons now. Preact alone has 5. The compiler writes the code with its long names and line ends. The loop that runs a page can load and listen to streams, so its code for both is in every script, also in that of a counter, which does neither.
- The words that the library says itself are English: `This is needed.` beside a field, `Loading...`, `Try again`, and the reasons of a call. A page in another language uses `get` in place of `show`, but has no way to change the reasons of a draft that no check of its own gives.
- A `choice` needs `Display` of its values, which an `Option` does not have. One that can be empty has a type of its own, or shows a `piece` of the state.
- No styles in the code of a page, and no router for parts of a page.
