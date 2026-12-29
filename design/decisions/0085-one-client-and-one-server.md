# 0085 — One Client, One Server, and What Comes from Outside

**Date:** 2026-12-24

**Status:** Decided. It is the part `std/net` of the new library (decision 0074): `tcp`, `urls`, and `http`. What stays right in 0014, 0017, and 0048 stays; the names there are the old ones.

## Context
`std/http` had 111 public names, of which a person needs about 55. One client and one server had five effects, there were six ways to answer, and two clients whose `get` meant different things: one gave a `Response` whatever its status was, the other a value or a failure. One had no limit of time. A public list of URLs found 359 cases in which `url.host` was another server than the one that a browser asks.

## One name, one meaning
- **`Http`, `HttpServer`, and `HttpStream`** are left of five effects: asking, listening, and a route that reads or writes in parts. The other two came from the wish that a handler written by hand has few clauses. Nobody writes one, because `http.answered` is there, and what goes around requests, such as a token, saw only half of them: an upload in parts went out without its token. Their operations have names of their own and may change, so no operation hides a function that checks something first.
- **A status from 400 on is a failure, everywhere.** `error.status() == Some(404)` asks for one. Go and `fetch` give an answer, and each program writes the same `if`, or forgets it and reads the text of an error as its data. The failure has the whole answer.
- **Limits for `Http.get` too:** 30 seconds and 16 MiB. A server that takes a connection and says nothing held a task forever.
- **`http.json(note)`, `http.text(..)`, `http.html(..)`** have the status 200, and `status: 201` says another one. They take the place of eight functions with the status in front.
- **An answer is a value, and in parts it is what the function gives in the end:** `http.stream_answer`, `events.answer`, and `socket.accept` give a `Response`. A route has one type.
- **`Client.new(address, within: .., proxy: ..)`** has parameters with default values, and the type is opaque, so a setting that is added breaks nobody.
- **The time limit is part of the request** in the runtime library, not `async.timeout` around it. So asking needs no `Async` in its signature, and a request of a page can have one as well.

## What a URL is
`Url` follows the URL Standard for the names of servers, because a program compares them with lists: `http://0x7f.1`, `http://example.com\@evil.example`, and `http://0177.0.0.1` have to say where a browser goes. We refuse more than it does where two programs would read a text in two ways, or a secret would be in it: a password, and spaces and line ends, which a browser leaves out silently.

**Names with letters outside of English are refused.** The form that the network knows (`xn--…`) needs the tables of UTS 46 and of normal forms, 100 KB or more in each program and page, and new ones with each Unicode. Three ways were there: to have the tables; to pass the name on as it is, which was so before, and is wrong, because `bücher.de` and `bu\u0308cher.de` are the same server; and to refuse, and say which form is taken. Such names reach a program mostly from the address line of a browser, which copies them as `xn--`. The runtime library refuses the same, so the client and `Url` agree. This is 58 cases of the public suite in `tests/suites/urls/refused.txt`. If programs need it, the tables can be a module of their own that only those pay for who import it.

**A step of a path that is only dots cannot be written.** `%2E%2E` is `..` for a browser, nginx, and for us, so `below` fails, and a `Client` refuses such a path. The old comment promised that no text could lead elsewhere, and it was wrong.

## Limits that nobody has to know
Each thing that somebody outside sends has a limit of size and of time (`[PRG-183]`), and none of them needs a setting to be safe. Four choices are not those of others:
- **A connection waits 620 seconds** for the next request, not 5 as in Node. A load balancer keeps its connections for a while, and if the server closes one first, it sends a request to a connection that was just closed, and people see 502 now and then. It was 75 seconds at first, because nginx, HAProxy, and AWS take 60 or less. Tried with real ones: Traefik keeps them for 90 seconds, Caddy for 120, and the load balancer of Google for 600, for which Google says to take 620. A connection costs a few kilobytes, and a full server closes the longest idle ones anyway. The server of Go has no limit at all.
- **A body has to come with 240 bytes in a second**, as in Kestrel, besides the pause of 10 seconds. Without it, a body of 2 MiB that comes one byte each nine seconds holds a request for half a year.
- **An answer that nobody takes** ends after 60 seconds. The time runs only while bytes wait, so events over time and web sockets are not touched.
- **A route has no limit of time.** Its work belongs to the program, which knows whether ten minutes are right, and `around.timeout` is one line.

**The client looks at the reason why HTTP/2 ended a request**, for which it uses `h2`, the crate below `hyper` that the server of gRPC uses as well (decision 0054). A server that takes no more requests on a connection says which ones it did not begin. nginx does so after a thousand requests, and everyone who is replaced. Before, one in seven requests failed beside an nginx that did it after seven.

`just check-proxies` puts nginx, HAProxy, Caddy, Traefik, and Envoy between a service and its client, because only the program of somebody else shows such mistakes: with ours at both ends, a client that still sent a body got its 413, and behind nginx it got a 502. `just check-clients` asks a service with curl and the clients of Node, Go, and Java for the same reason: a body after the status 204 went unseen until curl refused it. It also puts a proxy between our client and our service that cuts connections by chance, and compares what both believe was done.

An `Array[u8]` takes eight bytes for each byte on the native target (decision 0044), and up to twice as much while it grows. So an answer of 16 MB costs a client 260 MB for a moment. The limits count the bytes that came. What is large belongs into `streamed`, `static.files`, `client.open`, or `upload.save`, which hold 64 KiB at once.

A request that two programs could read in two ways is refused before the program sees it (`[PRG-184]`). hyper leaves this to its callers.

## The address of a person
`x-forwarded-for` is a text that anybody can send. So it counts only if `serve` names the proxies, and then from its end: the last address that is not one of the proxies is the last that somebody saw who is believed. Taking the first address, as many programs do, lets everybody choose their own.

## Connections of the client
An HTTP/1.1 connection can take the next request a moment after its answer was read, when another thread has seen the end as well. The old library kept it only then, so a request in this moment opened a new one, and a program that asked one thing after the other had many of them under load. Now the connection is kept as soon as the program has read the answer to its end, and the next request waits up to 20 ms for the other thread. Waiting is only right because the bytes of the answer are all here: the connection is ready, or it is closed, without another word from the server.

Requests over HTTP/2 share a connection, so what one does must not reach another. The answers of all of them have as much room as the protocol allows, 2 GB, while each has 2 MB: with 5 MB for all, as hyper has it, three that a program held open stopped every other one. A server gives the bodies of a hundred requests the room for a hundred, and each 256 KiB in place of 1 MB. So one upload is slower to a server that is far away: 2.5 MB in a second at 100 ms. The server of Go keeps 1 MB for one and for all, and there one upload that waits stops the others. More for all would let a client fill the memory.

A connection that died without a word looks like one whose server is slow. The client asks nobody whether the server is still there, because some servers end a connection for too many such questions. It looks at what came: if a request was given up and nothing came for a second, the next one gets a new connection. If the server was only slow, that costs one handshake.

A `Post` takes no connection that was idle for more than 4 seconds. If the server closes it in the same moment, nobody knows whether the request was taken, and it cannot be sent again.

## Tests with and without a network
`http.answer` asks routes, `http.answered` lets a client talk to them, and `http.served` starts the real function `serve` of a program at a free port. The last one needs no setting for the port in the program: it handles `HttpServer` around it. `tcp` has the same three words.

## Not chosen
- **A builder for the client or a type for settings.** Parameters with default values do the same with less to learn.
- **Redirects that keep headers of a client for subdomains,** as curl can be told. Which domains belong together is in a list that changes each week.
- **Following answers in `http.answered`.** A test sees the answer that points elsewhere.
- **A limit for requests of one address in `serve`.** `around.rate_limit` has the key from the program, which knows whether an address is a person or an office.

## Reconsider if
- Programs that take addresses from people have to know names in other alphabets.
- hyper refuses bodies with other encodings than chunks and requests without a host itself.
- HTTP/3 is wanted. It is another transport below the same three effects.
