# 0048 — Routes, and HTTP as People Expect It

**Date:** 2026-12-22

**Status:** Accepted.

## Context
A server was a function from a request to a response. Every program split paths by hand, read JSON in five lines, wrote its own 404 and 405, and forgot `HEAD`. Whoever knows Axum, Hono, or `net/http` with chi expects routes, records from requests, and what goes around a group of routes. `std/http` also had eight ways to listen, which differed in TLS and in whether bodies came whole.

## Choice
- **An array of routes is the server** (`[PRG-61]`). `http.serve` takes it, a test asks it with `http.answer`, and groups are functions from arrays to arrays. There is no builder and no router object. The most specific path answers, so the order of an array never matters, and two routes for the same requests stop the program at its start.
- **A route has a row of effects.** `Route[Database]` says what its function can do. What goes around routes can take an effect away: signing in handles `Session` for the routes inside, so a route that needs a person cannot be put outside. Other languages put the person into an untyped map on the request.
- **Functions take a `Request`, and read from it.** `request.part("id")`, `read_json()`, and the others give the type that the program asks for. The other way is a function with a parameter for each part, `fn(id: i64)`, which finds a wrong name before the program runs. It needs a second form for a route that also wants the query or a header, and a unit for one without parts. Reading by name is what every other library does. A name that the route does not have gives 500 and says so.
- **What does not fit is a failure of the type `Refusal`**, which a route turns into an answer (RFC 9457). So the functions stay short, `or_fail` of `Option` and `?` of `Result` work with it, and the types say who can refuse.
- **`deriving (Decode)` is enough** for queries, forms, headers, and parts of a path. Texts have no types, so the library tries what the type may want, field by field, and reads the failures. A second trait for texts would have to be derived by every type.
- **Decoding tells every mistake.** The derived code reads all fields before it fails, and an array all elements. It costs a `Result` for each field of a record with more than one field.
- **One way to take requests.** `HttpServer.next` gives a request as soon as its head has come, and the route decides whether its body is read first and how large it may be. So a refusal needs no body, and an upload needs no other server. `HttpsServer`, `HttpParts.listen`, `serve_in_parts`, `serve_tls`, `serve_tls_in_parts`, `body_stream`, and the setting `in_parts` are gone. `HttpSetup` stays apart from `HttpServer`, because a program without TLS gets a start program of about half the size.
- **2 MiB is the limit of a body**, and was 16 MB. A route that needs more says so.
- **Web sockets are written in Asterion** on two small things of the runtime library: an answer 101 gives the connection to the program, and a request with `upgrade` too. The protocol without extensions is 300 lines, and the client of Node talks to it. `tungstenite` would bring nine packages and a second way to wait.
- **Answers are packed where a program says so**, with `around.packed`, because the length of a packed answer can tell a secret in it when a text of an attacker is next to it (the attack is called BREACH). The function packs nothing that a page of another site could have asked for with the cookies of a person, so it can stand around a whole server. It has the whole answer in memory, at most 4 MiB, because an encoder for each open answer would take up to 8 MiB for as long as a slow client reads. It is not a part of `serve`: then every server would need the full start program (`0050`).
- **`http.answered` replaces `remote.service`**, and `std/remote` uses `std/http/events` for its streams, so that each is written once.

## Packages
None is new. The full start program is 7,243,728 bytes instead of 7,215,056, and the plain one 2,852,400 instead of 2,836,016.

## What we did not choose
- **A description for OpenAPI.** The routes know paths and methods, but not the types that a function reads and writes: these are inside of it. Types would have to describe themselves, with a derived trait, and each route would have to name them. `asterion api describe` (`[PRG-25]`) has types for a page and its service. `route.list` gives the paths, for a test.
- **Compression of web sockets** (RFC 7692), and web sockets over HTTP/2 (RFC 8441). Browsers open a connection of HTTP/1.1 for them.
- **Several ranges in one answer** for a file. Nothing that people use asks for them; the whole file is a right answer.
- **A web socket in a page.** Values over time (`[PRG-24]`) do what a page needs, and come back by themselves.

## Reconsider if
- Programs want a description of their routes for others. Then `Decode` and `Encode` get a sibling that describes a type.
- A row of effects of a type can be widened by the language. Then `Array[Route[Clock]]` fits where `Array[Route[App]]` is wanted, and a part of an app needs no type parameter.
