# 0139 — A Service Answers with a `match`

**Date:** 2026-12-31

**Status:** Decided. Rules: `[EXP-68]`, `[PRG-300]`. Built so far: paths as values and as patterns, and what a service that is one function needs. Until routes are gone, both ways work. Then this takes the place of [0048](0048-routes-and-first-class-http.md).

## Context
A service was an array of routes, such as `Route.get("/orgs/:org/apps/:app", access)`. Nobody could see from the line that `:org` is a name, where it goes, and that `request.param("org")` in another function has to have the same text. The compiler checked none of it. What goes around some routes, their order, their limits, and a path in front of a group each had a function of their own to learn.

Routes were slow as well. The server looked at each one until one matched. Without a network, a request took 5 µs with five routes and 71 µs with 42. With five routes, 54 of the 133 changes of counts that all threads share were for the table of routes (measured on 2026-12-31).

`match` can do all of that, and everybody knows it from the rest of the language.

## Choice
```ml
fn answer(request: Request) -> Response does Orders, Fail[Refusal] {
  match (request.method, request.path()?) {
    (Get, path"/orders/${id}") => find(http.part(id)?)?
    (Get, path"/files/${..rest}") => file(rest)?
    _ => http.not_found()
  }
}
```

- **The same text writes a path and reads one.** `path"/orders/${id}"` as an expression puts `id` into the path as one step, with `%` codes for what it needs. As a pattern it gives `id` back. So what one side writes, the other one reads, whatever is in it, and no value from outside leads elsewhere.
- **The tag is there because the rules are not those of an ordinary text.** `${id}` is always one step. Without a tag, `"/orders/${id}"` would look like a text, for which a last name would take `7/delete` too.
- **The compiler knows no name but an empty trait.** `Steps` marks an opaque type around an array of texts. A package has a tag of its own with a type, that trait, and a function.
- **It is an array pattern.** The checker turns the text into one, so an arm that never runs, and a `match` that forgets something, are found as everywhere, and both targets had nothing to learn but the rest of an array.
- **`${..rest}` is a path again.** So a part of a service is a function that takes a path, does not know where it is, and can be tested alone. A sign-in before it holds for all of its addresses.
- **What is matched was checked before.** `request.path()` refuses `//`, `..`, and codes that are no text. A handler never gets an empty `id`, also not for `DELETE /files/`. A `/` at the end says nothing, because it would be such an empty step.
- **An empty text, `.`, and `..` have no form as a step.** A link with one of them gets U+FFFD in its place, which a service refuses with a reason in the log. A panic would break a page with a thousand links because of one record without a name.
- **The text as it came is `raw_path`,** so that nobody decides by it without noticing: `/%61dmin` is `/admin` too.

## What we did not choose
- **`["orgs", org, "apps", app]`,** which worked without a change of the language. It is right, but a reader has to work out that an array is a path.
- **The pattern without a tag.** It is easier to read, and looks as if the rules of ordinary texts held.
- **A second `match` for the method inside of each arm.** Whoever forgets it lets a link do what only a `Post` may.
- **`${..rest}` in an expression.** The function of the tag gets texts, and would have to be told which of them are several steps. `at.join(path"/${id}")` is an ordinary function for that.
- **405 without writing it.** The server cannot find out which methods an address has without running the function, and the compiler only if it knew our library. `http.only` is one line, and without it the answer is 404.

## What has to be measured
The speed of a `match` with many addresses is not measured yet. The goal is that a service with 42 addresses takes at most 1 µs longer for a request than one with a single address, as one `match` and as a large service with four small ones. If it takes longer, the compiler has to compare a step that several arms begin with only once.

## What it costs
A list of all addresses, which `Route.list` gave, does not exist any more. Only tests of routes used it.
