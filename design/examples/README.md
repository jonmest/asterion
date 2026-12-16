# Example Programs

Complete programs written to test the specification. They follow the grammar and were checked against the rules by hand, because no compiler exists yet. The libraries `postgres`, `kafka`, and `ui` are imagined, so their functions show what such libraries could look like.

| Program | Shows |
|---|---|
| `shop_api` | Types with built-in checks, and a typed API shared by frontend and backend |
| `shop_backend` | Event sourcing with a pure domain, layers, a database, a message queue, and in-memory tests |
| `shop_frontend` | The Elm Architecture: pure `update` and `view`, and remote calls as commands |
| `account_actor` | A task that owns its state, messages, and replies that cannot be forgotten |

The compiler SHALL be able to check and run these programs at the milestones named in `../plan/implementation-plan.md`.
