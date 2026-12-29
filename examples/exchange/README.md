# Exchange

A small stock exchange in Asterion, built to push the language: an order book, a clearing house
with accounts and holds, two services that talk over a versioned API with streams, a browser
trading floor, a deterministic simulator, and a fault scenario that leaves a trade unsettled and
settles it once on the next tick.

This is a workspace of four packages:

| Package | What it is |
|---|---|
| `exchange_api` | The public API as an effect `Exchange`, the validated input types, the stream of changes, and `api.lock` |
| `clearing_api` | The inside API as an effect `Clearing`, with holds, settlement, and accounts, and `api.lock` |
| `exchange` | The pure book and ledger, the matching engine actor, the clearing service, the HTTP clients and servers, file persistence, the deterministic simulator, and every test |
| `exchange_web` | The browser trading floor, made with `std/web/page` |

## Run it

Tests and formatting, from the root of the repository:

```sh
asterion test examples/exchange
asterion fmt --check examples/exchange
```

The deterministic scenarios need no network and no browser:

```sh
asterion run examples/exchange/exchange -- simulate
```

They show a resting sell filled in two parts at the maker's price, holds and cancellations, an
outage in the middle of a settlement followed by a retry, and a refused order while the clearing
house is down. Every scenario ends by checking the exchange's invariants.

The two services run in separate processes. Giving each a folder keeps the ledger and the engine
across a crash or a restart:

```sh
asterion run examples/exchange/exchange -- clearing /tmp/exchange/clearing &
asterion run examples/exchange/exchange -- exchange /tmp/exchange/engine &
```

Without the folders they keep everything in memory, so start both again and not only the exchange,
whose numbers begin at 1 again. The clearing service answers at
`http://127.0.0.1:8094` (`CLEARING_ADDRESS`), and the exchange at `http://127.0.0.1:8093`
(`EXCHANGE_ADDRESS`), and calls clearing at `http://127.0.0.1:8094` (`CLEARING_URL`).

The trading floor page:

```sh
asterion build examples/exchange/exchange_web
asterion dev examples/exchange/exchange_web --api http://127.0.0.1:8093
```

Open the address that `asterion dev` prints. The page listens to one change stream and applies
each change to the book, tape, orders, and account it already loaded, so a page stays current
without loading again. The order form checks every field with the same functions of
`exchange_api` that the service runs.

Calls by hand, as the API describes them:

```sh
curl -s -X POST http://127.0.0.1:8093/api/exchange/submit \
  -H 'content-type: application/json' \
  -d '{"input":{"client_id":"m1","trader":"maker","symbol":"TEA","side":"Sell","kind":"Resting","price":"10.00","quantity":4}}'
# {"id":1,"client_id":"m1","trader":"maker","symbol":"TEA","side":"Sell","kind":"Resting","price":"10","quantity":4,"filled":0,"status":"Open"}

curl -s -X POST http://127.0.0.1:8093/api/exchange/submit \
  -H 'content-type: application/json' \
  -d '{"input":{"client_id":"a1","trader":"ada","symbol":"TEA","side":"Buy","kind":"Resting","price":"10.00","quantity":2}}'

curl -s 'http://127.0.0.1:8093/api/exchange/book?symbol=%22TEA%22'
curl -s 'http://127.0.0.1:8093/api/exchange/tape'
curl -s 'http://127.0.0.1:8093/api/exchange/account?trader=%22ada%22'
curl -s -N -X POST http://127.0.0.1:8093/api/exchange/changes
```

The read operations are `book`, `orders`, `tape`, `account`, and `stats`; they are sent with
`GET` with each argument as JSON in the query, and return `{"version": n, "value": ...}`.
`submit`, `cancel`, and `changes` are sent with `POST`. `changes` is `text/event-stream`, one
`Versioned[Change]` per event. The clearing service answers at `/api/clearing` with the same
conventions.

## What stays true

`checks.ast` checks a snapshot taken through the public API:

- a book is sorted on both sides and never crossed;
- the quantities on the books add up to what open orders have left;
- each order's filled quantity adds up from the tape and never exceeds what it asked for;
- accounts never have negative cash or shares, and never hold more than they have;
- total cash and total shares of each symbol are the same as at the start;
- once every trade has settled, held cash and held shares equal what open orders still need, and
  each account has what the trades on the tape gave and took.

The scenarios run these checks after a calm market, cancellations and refusals, a clearing outage
that fails the first settlement and recovers on a 250 ms tick, and a clearing house that refuses
every call. Each scenario also prints what happened in plain lines. `storm_test.ast` runs them
after orders that the computer makes up, on days when calls of the clearing house or their answers
get lost, after the engine was killed at any of its saves, and after saves that failed.

## How a trade settles

1. The engine task receives a `submit` message on its channel. The business state is pure:
   `engine_plan.plan_order` validates the symbol and trader, matches through `book.execute`, and
   computes the updated book, orders, and trades.
2. The engine uses up the order's number and saves it, and then asks the clearing house to
   `hold` the order's cash or shares. A refusal returns an `OrderProblem` and no order. So does a
   call without an answer, but then nobody knows whether the hold exists, so the engine asks the
   clearing house to `release` that number until it says yes, and no other order ever gets it.
3. The engine commits the plan and saves its snapshot before asking clearing to settle. A crash
   after a settlement cannot lose a trade: the trade is still marked unsettled in the file, and
   the retry loop settles it again, while the clearing house ignores a trade that it has already
   settled. If the snapshot cannot be saved, as on a full disk, the order is refused with
   `NotSaved`, and nothing is asked of the clearing house until a save succeeds. Otherwise a
   crash would bring the same trade number again for another trade, which would look settled
   although nothing moved. The clearing house refuses such a trade as well.
4. Trades that settle stay on the tape; trades that cannot settle stay as `settled: false`.
   A background task sends `RetryPending` every 250 ms while the inbox is open. The engine retries
   all unsettled trades and releases the holds of cancelled orders whose trades have settled, and
   of orders whose hold got no answer. What a buy order held above the price that it got is free
   as soon as the trade settles.
5. Every change is published with the next version number on a `Publisher`. The clearing house is
   asked for the accounts of the known traders so pages get `AccountUpdated` events too.

The clearing ledger is saved with `Files.write_text` (a new file renamed over the old one) after
each change, under one `Lock` of `std/async`. The engine snapshot is saved three times for a
submitted order: before the hold, before settlement, and after it, so the file never claims more
settlement than the clearing house has done, and names every hold that may exist for nothing.

## Files

```
examples/exchange/
  asterion.toml              workspace
  README.md
  FEEDBACK.md                what building this taught about the language
  exchange_api/src/lib.ast   validated types, Change, Exchange effect, api()
  clearing_api/src/lib.ast   Clearing effect, ClearingProblem, api()
  exchange/src/
    book.ast                 pure order book: price-time priority, partial fills, fill-or-kill
    ledger.ast               pure clearing ledger: holds, settlement, release, invariants, JSON
    ledger_file.ast          atomic ledger file load and save
    clearing_room.ast        in-memory Clearing handler, with optional simulated settle failures
    clearing_files.ast       file-backed Clearing handler
    clearing_client.ast      Clearing handler that calls the service over HTTP
    engine_plan.ast          pure plan for submit and cancel
    engine.ast               engine actor, retries, publishing, versions, handoff to Clearing
    journal.ast              engine snapshot file, memory journal, recording journal for tests
    checks.ast               invariants over a snapshot from the public API
    sim.ast                  deterministic simulator, fixed clock, simulated clearing
    scenarios.ast            showcase scenarios and their reports
    main.ast                 clearing | exchange | simulate
    *_test.ast               scenario, restart, storm, full disk, and full page-through-service tests
  exchange_web/src/
    forms.ast                order form state and shared validation errors
    app.ast                  routes, live data, pure change application, page
    main.ast                 screen.run
```

## Limits of this example

It is a demo exchange, not a production one. It has no logins, no TLS, and no database; it keeps
one snapshot file per service, which grows with every order. The simulator runs the engine and
clearing in one process with a fixed clock, so it tests the same code under controlled failures,
not real network timing. The single stream and single snapshot file are fine for a demo and not
for a busy market.
