# Example Programs

Complete programs written to test the specification. They follow the grammar and were checked against the rules by hand, because no compiler exists yet. The libraries `postgres`, `kafka`, and `ui` are imagined, so their functions show what such libraries could look like.

| Program | Shows |
|---|---|
| `shop_api` | Types with built-in checks, and a typed API shared by frontend and backend |
| `shop_backend` | Event sourcing with a pure domain, layers, a database, a message queue, and in-memory tests |
| `shop_frontend` | The Elm Architecture: pure `update` and `view`, and remote calls as commands |
| `account_actor` | A task that owns its state, messages, and replies that cannot be forgotten. `examples/account_actor` runs, with a channel for each answer in place of the replies, which need `once` |

None of them runs yet. `shop_backend/src/domain` uses only the language of `../spec/`. The others also use ideas from `../later/`, such as tasks and remote calls.
