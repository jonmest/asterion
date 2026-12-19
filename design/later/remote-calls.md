# Typed Calls Between Programs

**What:** An effect can describe the API between a frontend and a backend.

**Why later:** It makes the language responsible for time limits, retries, access checks, and logging. Those belong in a library.

**Come back when:** Two programs written in Asterion need to talk to each other.

**What happened:** The language has it now: `std/remote`, `deriving (Remote)` on an effect, `[PRG-20]` to `[PRG-23]`, and `decisions/0026-an-api-is-an-effect.md`. It differs from the rules below: the written functions are `Notes.through` and `Notes.serve`, the type of the calls is `NotesCall`, and the version is a text that a person changes. What is still here:
- Time limits, request IDs, retries, one place to observe all calls, `Secret[T]`, and an export as OpenAPI (`RMT-04`, `RMT-05`, `RMT-09` to `RMT-12`, `RMT-14` below). A part of the first two is `[PRG-21]` and `[PRG-23]` now: a command of a page waits at most 30 seconds, without sending the time that is left, and a page sends a `request-id` that the service shows, which nothing uses to send a call again. The check of compatibility of effects (`RMT-13`) is `[PRG-25]` to `[PRG-27]` now, without stored data.
- Failures on the way at the place of each call (`RMT-02`). Today they end the code under the handler of calls, and the failures that an operation declares come with the operation, so there are no two `Result`s inside each other.

An effect can describe an API between two programs, typically a frontend and a backend. Both import it from a shared package.

## 1. Declaring an API
- **[RMT-01]** An effect marked `deriving (Remote)` can be called over a network. Neither the effect nor its operations SHALL have type parameters. Every parameter and result type SHALL implement `Codec`, which rules out functions and `local` values.
  ```ml
  pub effect OrderApi {
    fn place(order: NewOrder) -> Result[OrderId, OrderError]
    fn status(id: OrderId) -> OrderStatus
  } deriving (Remote)
  ```
- **[RMT-02]** **Failures are visible:** Calling an operation of a remote effect also requires `Fail[RemoteError]` at the place of the call, whichever handler is installed. `RemoteError` covers problems with the call itself: the server cannot be reached, the call timed out, access was denied, the data was not accepted, or the server failed. Expected business errors belong in the operation's own result type.

## 2. Calling
- **[RMT-03]** The compiler generates a handler function (`[PRG-09]`) named `client` that sends each operation to a server. The server's answer is decoded before the caller sees it.
  ```ml
  // generated: fn client[T, E](server: Server, body: local once fn() -> T does (OrderApi, E)) -> T does Net, Async, E
  OrderApi.client(server, fn() {
    match try OrderApi.place(order) {
      Ok(Ok(id))     => show_receipt(id)
      Ok(Err(error)) => show_problem(error)
      Err(remote)    => show_retry(remote)
    }
  })
  ```
- **[RMT-04]** Every call SHALL have a time limit, with a default set on the client. The remaining time is sent along, so the server can stop work nobody is waiting for.
- **[RMT-05]** Every call carries a unique request ID, which stays the same when the call is retried. The client SHALL only retry a call that may have reached the server if the server has announced that it remembers answers (`[RMT-09]`).

## 3. Serving
- **[RMT-06]** The compiler generates a sum type `Call` with one variant for each operation, such as `Place(NewOrder)` and `Status(OrderId)`. Incoming data SHALL be decoded, including the checks of opaque types (`[MOD-21]`), before a `Call` exists. Data that fails is refused without running application code.
- **[RMT-07]** `call.run()` performs the operation once and returns the encoded response. The server handles it like any other effect. The operation's result is encoded:
  ```ml
  fn answer(call: OrderApi.Call, caller: Caller) -> Response does Orders {
    handle call.run() {
      OrderApi.place(order) => resume(Orders.place(caller, order))
      OrderApi.status(id)   => resume(Orders.status(caller, id))
    }
  }
  ```
  If answering a call raises a `Fail`, the server logs it, reports "the server failed" to that caller without details, and goes on serving others.
- **[RMT-08]** **Access:** The generated function `serve` makes a route for a web server. Besides `answer`, it requires a function that decides who may make each call and says who the caller is. Because that function matches on `Call`, adding an operation without deciding its access is a compile-time error.
  ```ml
  // generated: fn serve[C, E](
  //   access: fn(local Request, Call) -> Result[C, Denied] does E,
  //   answer: fn(Call, C) -> Response does E,
  // ) -> Route[E]

  fn access(request: local Request, call: OrderApi.Call) -> Result[Caller, Denied] {
    match call {
      Place(_)  => signed_in(request)
      Status(_) => Ok(Anyone)
    }
  }
  ```
- **[RMT-09]** **Repeated calls:** A server MAY remember its answer for each request ID and return it when the same ID arrives again. The answer SHOULD be saved in the same database transaction as the work itself. Operations that only read can be excluded.

## 4. Logging & Secrets
- **[RMT-10]** Client and server SHALL offer one place to observe all calls, with the operation name, request ID, trace ID, duration, and outcome. Arguments and results are only included on request.
- **[RMT-11]** `Secret[T]` holds a value that SHALL NOT appear in logs. Its `Debug` and `Display` output is always `[hidden]`. It is encoded normally, so it can be sent and received.

## 5. Compatibility
- **[RMT-12]** The encoding uses the names of effects, operations, fields, and variants, so renaming one is a breaking change.
- **[RMT-13]** `asterion schema check` compares remote effects and listed stored types with a committed description of the last release, and fails on breaking changes. It knows which side may be older: servers are updated before their clients, and stored data is never updated.

  | Change | In a request or stored data | In a response |
  |---|---|---|
  | New `Option` field | safe | safe |
  | New required field | breaks | safe |
  | Removed field | safe | breaks, unless it was an `Option` |
  | New variant | safe | breaks |
  | Removed variant | breaks | safe |
  | Renamed field or variant, or changed field type | breaks | breaks |

  Breaking changes to stored data are made by adding a version: `type StoredOrder = V1(OrderV1) | V2(Order)`, plus an ordinary function that converts old versions.
- **[RMT-14]** The toolchain SHALL be able to export a remote effect as an OpenAPI description for callers not written in Asterion.
