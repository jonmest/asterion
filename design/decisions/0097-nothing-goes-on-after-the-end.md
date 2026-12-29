# 0097 — Nothing Goes on after the End

**Date:** 2026-12-29

**Status:** Decided. It is in `[PRG-05]`, `[PRG-70]`, `[PRG-127]`, and `[PRG-191]`.

## Context
Programs were ended in the middle of each thing that they can do, by a signal, by force, by a failure, and by a panic. Most of them left nothing behind. Three things went on, or were lost:

- A statement of Postgres ran on after Ctrl-C and was kept, minutes later. The server is told to stop beside the other tasks, and the program was gone before that. After `SIGKILL` it ran on as well, because a server that works on a statement does not look at the connection. Whoever started the program again did the work twice.
- The last changes of a program with SQLite were in the file `-wal` and not in the database, because a thread still had the connection. A copy of the database alone missed them.
- A server closed its kept connections as soon as it was asked to stop. If a request was on its way on one, nginx answered 502 to a `POST`, which it does not send again.

## Choice
- **The program waits for up to a second at its end** until servers of Postgres were told to stop, and until the files of SQLite are closed. Only work that was begun counts, so other programs end as fast as before. A second is enough for a server that is there, and one that is away should not hold up the end.
- **The server is asked to look at the connection every ten seconds** with `client_connection_check_interval`, which everybody may set. A shorter time finds little earlier and costs a call of the system for each statement that is long. A server that is older than 14 or not on Linux is left as it is.
- **A kept connection has 400 milliseconds from its last answer for its next request,** and at least 100 from the moment in which the server was asked to stop. The answer says that the connection ends. A proxy with much to do sends the next request within this time, and when its connections end it takes those that it did not use for long. The end takes at most this much longer, and only with such a connection.

## What stays
- With HTTP/1.1, a request can still meet the end of a connection that was quiet for longer. Only the client can prevent that, by asking again. HTTP/2 has a message for it.
- A pooler between the program and Postgres is not asked to look at anything: it looks after its own connections.
