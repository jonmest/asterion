# 0053 — Accounts at Providers, and Sessions

**Date:** 2026-12-22

**Status:** Replaced by decision 0091.

## Context
Most services sign people in with an account of Google, Microsoft, or their own Keycloak, take tokens as an API, and ask other services with tokens. Doing this by hand goes wrong in ways that nobody sees until somebody uses them. `examples/projects_board` also had its own sessions, which every service would write again.

## Choice
- **Written in Asterion, without new packages** (`[PRG-71]`, `[PRG-72]`). OAuth is requests and checks, and `std/http` and `std/crypto` have what it needs. The packages of Rust for it bring their own client of HTTP and hide what is sent. The start programs did not change.
- **One effect for providers, with four operations.** They are what reaches outside, so a test can put itself between: that is how the tests give wrong ID tokens. `connect` keeps what providers say, so that all tasks share it. `std/cache` was not enough, because each answer is good for another time, an unknown key has to be asked for early, and a failure has to be shared too. Otherwise a hundred tasks would wait 10 seconds one after another for a provider that is away.
- **Providers are values.** What differs at Google, Microsoft, GitHub, Apple, and Auth0 is a field of `Provider`, so the code has one way through a sign-in, and a program can describe a provider that we do not know.
- **No store for a sign-in.** The cookie has only `state`, the path to go to, and the time. The nonce and the secret of PKCE are made of `state` and the key of the service, so four open sign-ins fit into one cookie. One cookie for each sign-in would let another site fill a browser with them.
- **`body` gets a `Result`.** Somebody who presses "cancel" is not a failure of the service. A program has to say what happens then.
- **Only signatures with a pair of keys.** OpenID Connect also allows ID tokens that are signed with the secret of the app. Every provider that we know can do better.
- **The kinds of sessions are two handlers of one effect**, so a program begins with a sealed cookie and gets a store later without changes in its routes. `Session[T]` keeps a person besides `T`, because signing out everywhere has to know whose session it is.
- **`SameSite=Lax` and not `Strict`.** With `Strict`, somebody who comes back from the provider is not signed in on the first page. Calls and forms of other sites are refused by what browsers say of them (`[PRG-22]`, `around.same_site`), or by the text in a form.
- **A provider for tests is in the library**, `std/oauth/pretend`, because every program with a sign-in needs one for its own tests. It is not a provider for people: it has no passwords and no pages.

## What we left out
Being a provider. Tokens that belong to a key of the sender (DPoP, or certificates), which are refused and not taken as if they were ordinary ones. Being told by the provider that somebody signed out there (back-channel logout). Sending the parameters of the start directly to the provider (PAR). The start of a sign-in for a program on a desktop through a port of this machine (RFC 8252), for which `access.on_device` is there.

## Checked with
The tests run against `std/oauth/pretend`, with each attack as a test. Once, a service ran against Keycloak 26.4 in a container: signing in, asking for the person, renewing, ending tokens, both kinds of guards, and a token in the name of the program. Google, Microsoft, GitHub, Apple, and Auth0 were not tried; what we know of them is from their documentation.

## Reconsider if
- A provider that people use signs ID tokens only with a shared secret.
- A program needs tokens that belong to a key, as banks ask for.
