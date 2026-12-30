# app_registry

A service that knows which organization can use which app. It hears of it in three topics of Kafka, whose messages each look different, keeps what it heard in Postgres, and answers over HTTP:

```
GET /orgs/acme/apps/mail
{"isActive":false,"why":"held","heldBy":[{"kind":"finding","id":"42"}]}
```

```
GET /orgs/acme/apps
[{"id":"calendar","name":"Calendar"}]
```

Messages can come in any order, and twice. The answer is the same, because the core looks only at the time that each source gave its events.

| Where | What |
|---|---|
| `src/core/` | The rules. No Kafka, no database, no clock: events go in, and an answer comes out |
| `src/sources/` | One module for each topic, which translates its messages into events of the core |
| `src/logs.ast` | What the service needs of a place that keeps events, and one in memory for tests |
| `src/logs_in_postgres.ast` | The same in Postgres |
| `src/inbox.ast` | Brings what arrives in Kafka into the logs |
| `src/web.ast` | Answers over HTTP |
| `src/main.ast` | Puts them together |

`asterion test` runs the tests. The one for Postgres needs a server, and says how to start one. `asterion run` starts the service; `src/config.ast` says which variables it reads.
