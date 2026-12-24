# 0091 — Sessions and Accounts in the Library

**Date:** 2026-12-24

**Status:** Decided. `std/web/sessions` and `std/web/oauth` take the place of `std/session` and `std/oauth`, and this record that of decision 0053, whose choices stay where nothing else is said here: written in Asterion, providers as values, no store for a sign-in, a provider for tests.

## Context
The two old modules did the right checks, but not everything around them was right:
- **A store of sessions that was away ended the service,** because the operations of `SessionStore` could not fail.
- **Two requests of one browser lost what one of them kept.** Each wrote the whole session back, so a basket in two tabs lost an item, and a request that was on its way while the person signed out brought the session back.
- **A visitor who was not signed in had no session,** so a basket or a message for the next page needed a second way.
- **Tokens and the secret of an app were a `String`,** and got into every `debug()` and every log of a value that had them.
- **Keys and tokens were renewed by the request that found them old,** which waited for the provider, and so did all others at that moment.
- **There were five ways to keep sessions,** with five names: `sealed`, `sealed_since`, `stored`, `in_memory`, and `redis.session_store`, and none for a table.

## Choice: sessions
- **`in_cookie` and `in_store` stand around the routes, and `in_database`, `in_redis`, or `in_memory` in `main`.** The routes know only `Session[T]`. A program begins with a cookie and gets a store later with two lines.
- **Every operation of `SessionStore` can fail,** so its handler can stand in `main`. `in_store` answers 503 for the one request that needed the store. It is not 401, because the person is not signed out, and a page that thinks so would send everybody to sign in at the same moment.
- **`in_cookie` and `in_store` do not fail.** A session that is too large is a 500, and why is in the `cause` of the answer, which `observed.logged` writes. With a failure of its own, neither could stand below `observed.logged(request)` together with `next()?`, because only one kind of failure can go through that, and every program has these three lines.
- **`SessionStore.change(id, before, after)` changes a value only if it is still what was read.** `Session.update` tries again with what is there now, so ten tabs lose nothing. The same with a number that counts versions would need one more column and says no more. `Session.keep` has a value and no function, so there the later one wins, and its text says so.
- **What was used and what is kept are two operations,** `renew` and `change`, and two keys in Redis. Noting that a session was used would otherwise write an old value back.
- **In a cookie, the answer that comes last wins,** and nothing can change that: the browser has the only copy. The module says it in its table, and `in_store` is for whom it matters.
- **A session gets a new name when somebody signs in,** so who planted a name before does not get in with it. What a visitor kept stays, and what belonged to another person goes.
- **That a session is used is noted once in each 24th part of `idle`,** so nearly all requests write nothing, and nearly all answers have no cookie.
- **The table keeps times as texts.** Tables of SQLite are strict, so it knows neither `timestamptz` nor `bigint`, and `integer` of Postgres is too small. A text such as `2027-01-15T08:10:00.000000Z` has the same order as the time in both, and a person can read it.
- **`in_redis` is in `std/web/sessions` and not in `std/database/redis`.** So all stores are found in one place, and who uses Redis for something else does not check the whole of HTTP. It imports only the parts of Redis that send a command.

## Choice: accounts
- **The effect `OAuth` has one operation,** and what goes through it is opaque. The four of before showed programs the insides, and a test that handled them by hand did not notice when they changed. A test that wants a wrong answer gives it to `instead` of `pretend.in_memory`, as the network would.
- **What is old is renewed behind the requests.** A task of `connect` does it, so nobody waits, and a provider that is away is not noticed for hours: its keys count for a day and its addresses for seven. The first request of all still waits.
- **A key that nobody knows is asked for at once, at most every 10 seconds.** Keycloak signs with a new key from the moment when it has it. A longer pause refuses good tokens for as long, and a shorter one lets anybody who makes up names of keys send more requests to the provider.
- **Tokens are renewed once for all tasks,** also a minute later: `renewed` keeps the answer under a digest of what was asked. Many providers take each `refresh` only once and end everything at the second use, because one of the two is a thief. So the question also goes on if the request that asked is cancelled: somebody who loads a page again while the provider answers would otherwise be signed out. Between two machines only a lock can do this, and the text of `renewed` says which one.
- **`Tokens.seal` is the only way to make a text of tokens.** They have no `Encode`, so nobody writes them into a table as they are.
- **A cookie for each sign-in has a random secret now,** and `state`, the nonce, and the verifier come from there. Before, they were made of the key of the service, so changing the key ended all sign-ins that were open. The address to come back to and the issuer are bound to it.
- **Each sign-in has a cookie of its own.** With one cookie for all of them, the answer that comes last says which ones are open, and a browser that opens again with five tabs could finish only one of the five.
- **`Guard.asking` wants the name of the API in the answer,** though RFC 7662 lets a provider leave it out. Keycloak calls a token good for everybody who asks, so a token for any other service of the realm would open the API (RFC 9700, 4.9.1).
- **`has_checked_email` is `false` for Microsoft in the code,** not only in the text: an organization can put claims of its own into its tokens.
- **`more` cannot change what the sign-in itself asks for,** and `max_age` is compared with what the provider says, because one that ignores it would let everybody in.
- **`pushed` sends the start to the provider first** (RFC 9126). It is off, because Google, Microsoft, GitHub, and Apple do not have it, and it is on by itself where a provider wants it.
- **A signed token of an app is for the issuer,** and not for the address where it goes (`aud`): with the address, a provider that is not honest could let us sign one for another provider. Microsoft takes only the address.

## RFC 9700, point by point
"Provider" is what a provider has to do. `std/web/oauth/pretend` does it, so that a program that relies on it can be tested, and is no provider for people.

| Point | Held | How, or why not |
|---|---|---|
| 2.1, 4.1.3 Addresses to come back to are compared letter by letter | Provider | `pretend` does. The address is sent as the program wrote it |
| 2.1, 4.11.1 Nobody is sent to an address from outside | Yes | `to` is a path of this service or `/`. `sign_out` goes to an address of the program |
| 2.1, 4.7 Another site cannot finish a sign-in | Yes | `state`, the nonce, and PKCE, each in a cookie that is sealed, for this host, and used once |
| 2.1, 4.4 Two providers are not mixed up | Yes | `iss` of the answer (RFC 9207) and of the ID token are compared, an answer without one is refused if the provider says that it always sends one, and each sign-in has its own address and its own cookie, which has the issuer in it |
| 2.1.1, 4.5 A code of somebody else is worth nothing | Yes | PKCE with `S256` always, also with a secret, and the nonce. No token is given to the program before both hold |
| 2.1.1 It is known whether a provider has PKCE | No | It is always sent, and `state` and the nonce protect as well, so nothing depends on it |
| 2.1.2, 4.6 No tokens in the address | Yes | Only the code flow is there |
| 2.2.1, 4.10.1 Tokens belong to a key of the sender | No | Nothing here can make such a token (DPoP, or certificates). An API refuses one, and does not take it as if it were an ordinary one. Google, Microsoft, GitHub, and Apple do not give them to the apps of others |
| 2.2.2, 4.14 A `refresh` works once | Provider | `pretend` does. The new one takes the place of the old one, and tasks share one request |
| 2.3, 4.10.2 Tokens are for one API and say for what | Yes | `Guard` has the name of the API, and there is none without. `bearer.needs` looks at a scope. `more` asks for a token for one service (RFC 8707) |
| 2.4 No passwords of people | Yes | It is not there |
| 2.5 Apps show who they are with a key | Yes | `with_key`. A secret is possible, because Google and GitHub have nothing else |
| 2.6 Addresses come from the provider | Yes | Except for GitHub and `Provider.new`. The issuer has to be the same, letter by letter |
| 2.6 Everything over TLS | Yes | Every address starts with `https://`, or with `http://` on this machine |
| 4.2.4 The code does not go to another site | Yes | `referrer-policy: no-referrer`, `cache-control: no-store`, and the state works once. The page of the program decides what is in it |
| 4.3 Nothing in the history of the browser | Partly | The code is, and works once. A form in place of a link (`form_post`) needs a cookie that every site may send, so it is only for Apple |
| 4.8 Nobody can take PKCE away | Provider | `pretend` refuses a start without it |
| 4.9 An API does not keep tokens | Yes | What is kept of them has a digest as its name |
| 4.9.1 A token goes only to its service | Yes | `sent_to` compares the server and the path, and follows no answer that leads elsewhere |
| 4.12 No answer with 307 | Yes | It is 303 |
| 4.13 A proxy in front does not pass on what others wrote | Outside | `proxies` of `HttpServer.serve` |
| 4.15 A program is not taken for a person | Partly | The provider has to keep them apart. The text of `subject` says to compare it with `client` |
| 4.16 The page of the provider in a frame, 4.17 messages between windows | Provider | Neither is here |

## What building and trying showed
- **`pretend` and Keycloak 26.4 print the same.** `sign_in/checks` has 27 lines about signing in, tokens, and refusals, and `just check-sign-in` compares them. It showed five things that the tests in memory did not:
  - Keycloak calls a wrong secret `unauthorized_client`. It counted as a fault of the person, who got 403. Now it is a 502, as for `invalid_client`.
  - It signs with a new key at once, so a pause of a minute between two questions for the keys was too long.
  - It asks an app for PKCE also for `on_device`, if the app is set up so. RFC 8628 has no PKCE, and others could refuse what they do not know, so nothing is sent: such an app needs a second one for its program without a browser.
  - A sign-in in the seconds after a question for the keys and a new key is refused. We saw it when one check gave the realm a new key while another one signed in. It works again after at most 10 seconds.
  - A realm that brings scopes of its own gets none of the usual ones, and then the ID token has no name.
- **The table of sessions could not be made in SQLite,** see above. The migration was only right for Postgres.
- **A test could not have two apps at one provider,** as a shop and the API that asks about its tokens. Now `pretend` finds the app by who asks, and a code of one app is worth nothing for the other.
- **The function that `sign_in.routes` gets could not use `Random` or `Clock`,** though the routes have both: the effects of the function and of the routes were compared letter by letter.
- **`sent_to` gave a token to a neighbour of the service.** It compared the text of the addresses, but `/api/../admin` is sent as `/admin`. A program that puts a text of a person into a path could have been made to send its token there. Now the two are compared in the form that is sent.
- **A token whose provider does not say when it ends was asked for again with each request.** Now it counts for five minutes. A number that is written as a text, as some providers do, is read.
- **A `refresh` was sent twice if the new token was over at once,** because what is no longer fresh was asked for again behind the request.
- **Somebody who signed in while they were signed out everywhere could get a session in Redis that no later `remove_all` found.** Now the session and its entry in the list of the person are written together.
- **A refused sign-in left no word in the log** if the answer was 403, and an issuer that is written wrongly in the program was such a 403. Now each refusal has its reason as the `cause`, and that mistake is a 502.
- **A second `state` or `code` in an address was left out without a word.** RFC 6749 forbids it, and it is refused.
- **Asking for a session, for a token, or for an API takes as long for five tasks as for one** (`[EFF-33]`), also over a real network: `sign_in/slow.ast`, and a table in Postgres whose every insert takes 0.3 seconds.

## What it costs
- **Checking and building a program.** `asterion check` of a program with sessions takes 0.10 seconds of work in place of 0.07, and of one with a sign-in 0.08 as before: only what a program reaches is checked ([decision 0093](0093-only-what-a-program-reaches.md)). Building takes 0.93 seconds in place of 0.73, and 1.4 as before.
- **A request.** Reading a session from its cookie and answering takes 28 microseconds, as before.
- About 3,100 lines without comments, in place of 2,100, of which the provider for tests has 620. There are 76 public names, in place of 80.

## What we left out
Being a provider for people. Tokens that belong to a key (DPoP, certificates). Being told by the provider that somebody signed out there (back-channel logout): it needs a list of sessions by the name that the provider has for each. A start through a port of this machine for a program on a desktop (RFC 8252), for which there is `on_device`. Encrypted ID tokens, and those that are signed with the secret of the app.

## Checked with
Keycloak 26.4 for accounts. Postgres 18, SQLite, Redis 6.2 and 8, and Valkey 9 for sessions. Google, Microsoft, GitHub, Apple, and Auth0 were not tried: what we know of them is from their documentation, and `pretend` plays them so.

## Reconsider if
- A provider that people use signs ID tokens only with a shared secret, or wants PKCE for `on_device`.
- A program needs tokens that belong to a key, as banks ask for.
- Somebody has to be signed out here in the moment when they sign out at the provider.
