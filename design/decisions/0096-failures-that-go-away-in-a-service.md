# 0096 — Failures That Go Away in a Service

**Date:** 2026-12-25

**Status:** Decided. It uses `CanRetry` of `[PRG-150]`.

## Context
A route whose database, Redis, or storage did not answer gave status 500, as a mistake in the program does. Four services that were written with nothing but the guide, and one example, each had a function by hand that made a 503 of it. Yet each of these failures knew already with `is_temporary` that it goes away.

## Choice
- **A failure of a route that `is_temporary` is an answer with status 503**, with the header `retry-after` if the failure names a time. Every other one stays a 500. Nobody who asked sees why, and the log has all of it.
- **The answer does not ask to send the request again.** The change may have been made already, as after a lost connection.
- **It is still a failure on its way out.** `next` of `Route.around` fails with `Away`, so a transaction around the routes is taken back. If the 503 were made at the route, the transaction would be kept.
- **Each failure of a route needs `CanRetry`.** Without it, nobody could tell a type that says nothing from one that says no. The consumers of Kafka and of streams of Redis ask for the same. An own type needs one line, `impl CanRetry for OrderError {}`, which the message of the compiler shows. Numbers and other simple types have it already.

- **The handler of an API and of a gRPC service is the function of a route, too.** `Notes.route(serving)`, `parcels_service(carrying)`, `Service.around`, and `server.pages` took a handler that could fail in any way and passed the failure on to the server, so one query that failed ended the whole service. They take three kinds of failures now, as `Route.get` does, and a fourth one is an error of the compiler. So a service of gRPC needs no `map_err` either.

### What stays different between HTTP and gRPC
- **What `resume` gives is a `Status`.** The operation of a `.proto` file declares `Fail[Status]`, because that is all that goes over the network, so a clause that wants its caller to decide gives one, with `Status.from_failure` if it has another failure. A failure that leaves the handler ends the call. Over the network, the caller sees no difference.
- **Without a network there is one.** In a test that runs the caller under the handler, a failure that leaves the handler ends the code of the caller, too, as with the handler of an API.
- **`next` of `Service.around` gives the end of the call.** It does not fail as `next` of `Route.around` does. So a transaction stands in the handler of the service, which is around each call.
- **An operation that gives a stream** has its failures in the stream, whose type names only `Status`: there `map_err(Status.from_failure)` stays.

## What we did not choose
- **A function to put around the routes.** It would get only the text of the failure, because `next` has one type of failure for all routes, and it would be forgotten.
- **503 for some types of the library.** The failures of a package or of the program itself would stay 500.
