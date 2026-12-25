# Example Programs

Complete programs written to test the specification. They follow the grammar and were checked against the rules by hand, because there was no compiler when they were written. The programs in `examples/` are the ones that run. The libraries `postgres` and `kafka` are imagined, so their functions show what such libraries could look like.

| Program | Shows |
|---|---|
| `shop_api` | Types with built-in checks, and a typed API shared by frontend and backend |
| `shop_backend` | Event sourcing with a pure domain, layers, a database, a message queue, and in-memory tests |
| `account_actor` | A task that owns its state, messages, and replies that cannot be forgotten. `examples/account_actor` runs, with a channel for each answer in place of the replies, which need `once` |

None of them runs yet. `shop_backend/src/domain` uses only the language of `../spec/`. The others also use ideas from `../later/`, such as tasks and remote calls.
