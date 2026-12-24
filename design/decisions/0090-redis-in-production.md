# 0090 — A Client of Redis for Production

**Date:** 2026-12-23

**Status:** Decided. It is `std/database/redis` of the new library (decision 0074), in place of `std/redis` with its 13 modules. It takes the place of decision 0051, whose choice stays: the client is written in Asterion on `Net`, and speaks RESP 2.

## Context
We tried `std/redis` against Redis 8.12, 7.2, and 6.2 and Valkey 9.2, with a network that was cut, silent, or forgotten, with a server that started again, lost its role, ran out of memory, or was busy, and with a cluster. The protocol, the reading of replies, and connecting again were right. This was not:
- **One command changed the connection of others.** After `redis.ask(cmd"select 1")`, everybody who got this connection read another database, and `get` gave `None` for keys that were there. After `multi` on its own, `get` of somebody else gave the text `QUEUED`, and their `set` was never done. After `subscribe` and `monitor`, everything was refused.
- **Ten workers that waited for work stopped everybody.** They held all ten connections, and a `get` failed after 5 seconds.
- **After a failover, writes failed for ever.** The connection to the server that only reads now worked, was given back, and used again. In 3.5 seconds, each of 33 writes failed.
- **An entry of a stream was handled by two programs at the same time**, because a member took several at once, and the last one waited for a second longer than the time after which another member gets it. One that always failed stopped the group for ever.
- **A failure did not say what is known.** A `get` without an answer and an `incr` without one were the same `TimedOut`, so neither could be tried again. A wrong password was a `NotConnected`, which says that trying again helps. A missing password was found by the first command and not by `connect`.
- **Secrets stood in failures:** `unknown command 'nosuch', with args beginning with: 'secret-password'`.
- **`redis.cached` failed the request** when Redis was away, or when a new version of the program could not read the old value.
- **The number of a lock began again at 1** when the server lost what it had, so a store that refuses smaller numbers refused everybody. If the answer to the question for the lock was lost, the lock stayed taken by nobody until it ended.

## Choice
- **A failure says what is known** (`[PRG-252]`). `ConnectionLost` is the only variant after which nobody knows. So the client knows which commands only read, and says `NotConnected` or `TimedOut` for them. The list has 86 commands. One that is not on it counts as changing something: that costs a try that would have been fine, and the other mistake counts a payment twice. `std/database` has the same variants with the same meaning.
- **Reading is tried once more on its own** if the connection had been used before. A server that starts again closes all connections, and the next question over each of them is the first to notice.
- **What changes a connection is refused before it is sent**, and the text says what to use. Cleaning the connection afterwards with `reset` would have cost a round trip for each command, or a list of those after which it is needed, which is the same list.
- **What waits at the server has a connection beside the others**, as a subscription has. There is no limit for them: each belongs to a task that somebody started.
- **The pool knows that the server is away.** In the first 5 seconds (`wait`), a command waits until the server is there again, so a restart is a pause and no failure. After that, commands fail at once, and one task looks for the server. Without this, each request of a service would wait 5 seconds for its cache while Redis is down.
- **`transaction` and `ask_all` fail if a command was refused**, with `Partly`, as most clients do. Before, a refusal was a reply among the others that nobody had to look at.
- **`consume` has the form of the one for Kafka** (decision 0077): the limit `within`, `retry_for` for what goes away by itself, `set_aside` for the rest, and the end after ten in a row. Two things are different, because a stream of Redis has no partitions: entries have no order among each other, so one that is tried again stops nobody, and a program says every ten seconds that it still works on its entries.
- **Nobody names a member.** The server gives the name. With a name of the program, two that had the same one by mistake would share their entries, and names of machines that are gone would stay in the group for ever. A member that nobody heard of for an hour and that has nothing left is removed when another one joins.
- **`Unhandled` holds the text of the failure**, and `consume` does not pass on the failure itself. So its text can name the entry, and a limit that ran out needs no failure of the program.
- **The number of a lock is about the microseconds since 1970**, and at least one more than the last one. So it stays larger after the server lost everything, unless its clock is set back.
- **A lock is asked for with a ticket** that the program knows before. Asking twice is the same as asking once, and giving back works also if the answer never came.
- **RESP 2 stays.** RESP 3 has types for maps, numbers, and truth values, but `T` in `Redis.ask[T]` says already what is wanted, and Redis 6.2 to 8 and Valkey speak RESP 2 in the same way. What only RESP 3 has, being told of changes to keys that a program keeps in memory, no program here needs.
- **Redis 6.2 is the oldest one.** It has everything that is used here. Nothing newer was worth a second way.
- **The server in memory gives the replies of a real one.** A program makes commands at random, sends them to both, and compares every reply, also the texts of refusals: 500 programs of 160 commands gave no difference on any of the four servers. The scripts of locks and streams are known to it by their text, because it has no Lua. It says of everything else that a real server is needed.

## Clusters and Sentinel
**There is no support for clusters**, and the failure says so. A cluster splits the keys over several servers. The client would have to keep a table of 16,384 parts, follow `MOVED` and `ASK`, and split `get_all`, `ask_all`, and `transaction` by server, where a failure of one part is a new kind of result. No program here needs it: one server took 38,000 commands a second in our trials, on a machine that was busy with other things. A service with one address in front of a cluster works.

**A Sentinel is not asked either.** It tells which server takes the writes. HAProxy, a service of Kubernetes, and every hosted Redis have an address that leads there, and with such an address a failover works: a reply that says that a server only reads closes the connections, and the next one finds the new server. Asking a Sentinel can be added without a change that programs see.

## What we did not choose
- **All tasks over one connection.** It is faster across a slow network. But then a large reply holds everybody up, a cancelled task leaves a reply that somebody has to throw away, and a limit that runs out ends the connection of all.
- **Telling the server to stop** when `within` is over. `client kill` from a second connection ends a script or a waiting command, but not what was done.
- **Watching keys** (`watch`). A script does the same in one step and needs no second try.
- **`evalsha` instead of `eval`.** It saves sending the text again. The largest script here has 650 bytes, and a server that forgot it would need a second question.
- **Values that are renewed before they end**, and one program that makes a value while others wait. Both need a lock per key, and a value that is made twice does no harm. `std/async/cache` does it within one program.

## What building showed
- **A place of the pool can be lost while a task is cancelled.** A task that waited for a place under a time limit could get it, and be cancelled while the limit around it ended. Then nobody had the place, and all others waited for ever. The place now counts as taken inside of the limit. A test cancels 1,800 tasks at any moment, and then lets the server answer only when three commands are on their way at once.
- **A failure has to stop new work first.** When `each` failed for good, `consume` gave the place of the entry free before the failure had ended the others, and began one more entry that it had to give back.
- **Programs that are killed:** four members worked on 4,000 entries while one was killed every second and another one started, 32 in all. All entries were handled, 3 of them twice. With members that were stopped in order, none came twice. With a network that was cut, silent, or forgotten for 30 seconds, all of 2,500 were handled, 5 of them twice. `consume` promises no more than that.

- **Four programs took one lock in turns for 40 seconds,** each through a network of its own that was cut, silent, slow, or refused. A second server saw at each moment who was inside: never two, and each number was larger than the one before.
- **The failure of reading a value had the value in it,** as in ``there is no variant `secret` ``. Its text now has the names of the fields and what the type wants. The key of a map is a value, so it is left out too.
- **A transaction loses what it should move.** Setting an entry aside was `xadd` and `xack` in one transaction. When the name of `set_aside` was a key of another type, the server refused the first and did the second, and the entry was nowhere. Now the second is only asked for after the first.
- **Redis 6.2 hides why a script was refused:** `ERR Error running script (call to f_..): @user_script:1: WRONGTYPE ..`. So locks and groups did not see that a server only reads. The client takes the reason out.
- **A server that changes its role wakes those who wait** with `UNBLOCKED`. That is no reason to give up, and the connection is closed as after `READONLY`.
- **A task can stop in the middle of a message** that it listens for, as with a time limit around `next`. The rest of the message would have been read as the next one, and whoever published it could have chosen what it says. Now the connection ends.
- **Redis 6.2 waits for ever** if `blpop` is asked to wait for one millisecond, so the shortest wait is two.
- **A clause that calls a closure takes turns** (`[EFF-33]`). `logged` and `measured` gave what they saw to a function, so one task that listened stopped all questions of the program. What they see goes to an effect now, and a test asks five times at once while another task listens.
- **The server in memory knew the time to wait from `wait`,** and a real one knows it from the command. A program that forgot the time in `blpop` passed its tests. Now both do the same.

## What it costs
- About 3,900 lines of Asterion without comments, instead of 2,100. The server in memory has 1,400 of them, and streams and the pool most of the others.
- **Checking a program.** `asterion check` of one that only uses Redis takes about 1.35 seconds of work instead of 0.95. `std/http`, which has the function that reads `%` codes in an address, and `std/session` are half of it, and the log, the numbers, and the traces the other half. A module of its own for these three, as `std/database/observed` is, would save 0.2 seconds. But a service has a database and Redis, and would have two modules `observed`, which the library forbids. So it is `redis.logged`, as `kafka.logged`. A service has all of them anyway.
- One `get` takes as long as before.

## Reconsider if
- Somebody needs a cluster.
- A program sends so many small commands over a slow network that connections are what it waits for.
