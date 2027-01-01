# Services

What programs use that talk to others: web servers, databases, messages, accounts, and logs. Read parts 1 to 6 of [the language](1-language.md) first. Every section here stands alone, so take the ones that you need:

- [Asking a server](#asking-a-server), and [answering requests](#answering-requests)
- [Keeping data](#keeping-data), and what happens [when saving fails](#when-saving-fails)
- [Running a service](#running-a-service): how it ends, how it is started again, and images
- [SQL databases](#sql-databases), [Redis](#redis), [DynamoDB](#dynamodb), and [files in an object storage](#files-in-an-object-storage)
- [Passwords and keys](#passwords-and-keys), [signing in](#signing-in), and [tokens](#tokens)
- [Logs, numbers, and traces](#logs-numbers-and-traces)
- [Kafka](#kafka), and [gRPC](#grpc)
- [Large bodies, events, and web sockets](#large-bodies-events-and-web-sockets), [TLS](#tls), and [connections without HTTP](#connections-without-http)

A page with a service behind it is in [Start](0-start.md), and part 8 of [the language](1-language.md) has more about it.

## Asking a Server
`http.get` sends a request and gives the answer:

```ml
import std/net/http (Http, HttpError)

fn title(url: String) -> String does Http, Fail[HttpError] {
  let title = http.get(url)
  if title.err().and_then(fn(error) error.status()) == Some(404) { return "no title" }
  title?.read_text()?
}

test "a missing book has no title" {
  with http.answered(fn(_) http.empty(status: 404))
  assert(title("https://example.com/books/2") == Ok("no title"))
}
```

A status from 400 on is a failure, and `error.status()` says which one it is. So nobody reads the text of an error as if it was the book. A request has 30 seconds, and an answer at most 16 MiB. In a test, `http.answered` answers with a function, or with [the routes of a service](#answering-requests).

A **client** is for asking one service many times. It keeps the address, the headers, and the limits:

```ml
import std/encoding (Codec)
import std/net/http (Client, Http, HttpError)
import std/net/urls

type Book = { id: String, title: String } deriving (Codec)
type NewBook = { title: String } deriving (Codec)

fn rename(id: String, title: String) -> Book does Http, Fail[HttpError] {
  let shop = Client.new("https://shop.example.com/api").with_bearer("the token")
  shop.put("/books/${urls.encode(id)}", NewBook { title })?.read_json()?
}
```

`urls.encode` puts a text from outside into an address as one step. A client refuses a path with a step `..`, and it never sends its headers to another address, also if an answer points there. `Client.new` has more to change, such as `within`, `most_bytes`, and `proxy`; the proxies of the environment (`https_proxy`) are used without a word. `client.open(request)` gives an answer that is too large for the memory in parts.

`Url` of `std/net/urls` reads an address. `url.host()` is the server that a browser goes to, so a program can compare it with those that it allows.

## Trying Again
A service that is asked over a network does not always answer. `async.retry` runs a block again if that helps:

<!-- with
import std/async (Async)
import std/encoding (Codec)
import std/net/http (Client, Http, HttpError)
type Book = { id: u32, title: String } deriving (Codec)
-->
```ml
fn book(id: u32) -> Book does Http, Async, Fail[HttpError] {
  let shop = Client.new("https://shop.example.com/api")
  async.retry(tries: 3) { shop.get("/books/${id}")? }?.read_json()?
}
```

The failure says whether it helps. A server that did not take the request, as with the status 429, is asked again, and so is one that did not answer. After a `post` without an answer, or with the status 503, nobody knows whether the server did it, so it is not sent a second time, unless the request has the header `idempotency-key`, by which the server knows it again. A 404 stays a 404. All of the block runs again: with two requests in it, the first is sent twice if the second fails, so each of them needs an `async.retry` of its own.

The pauses begin with a tenth of a second, double, and differ by chance, so that a thousand programs do not come back at the same moment. If the server says with `retry-after` how long it wants to be left alone, that is done. The client says how long one try may take, as in `Client.new(address, within: Duration.seconds(2))`, and `async.timeout` around `async.retry` how long all of them may take together. What is on its way when the time is over can still arrive, also after what the program sends next.

It is the same for a database: a transaction that got in the way of another one is done again, and one whose end nobody knows is not. If doing it twice does no more than doing it once, because a key in the table takes care of that, say so:

<!-- with
import std/async (Async)
import std/database (Database, DatabaseError, sql)
-->
```ml
fn pay(key: String, amount: i64) -> Unit does Database, Async, Fail[DatabaseError] {
  async.retry(repeatable: true) {
    let _ = database.execute(sql"insert into payments (key, amount) values (${key}, ${amount}) on conflict do nothing")?
  }?
}
```

A failure of your own needs one line, which says that another try does not help, `impl CanRetry for OrderError {}`, or a function `can_retry` that says when it does.

### Not Too Often
`Rate` of `std/async/rate` counts for each key, such as a name or an address. `take` fails with `TooMany`, which says how long it takes until the next one:

<!-- with
import std/async (Async)
import std/net/http (Refusal, Response)
import std/time (Clock)
-->
```ml
import std/async/rate (Rate)

fn sign_in(name: String, logins: Rate) -> Response does Async, Clock, Fail[Refusal] {
  logins.take(name).map_err(fn(problem) http.refusal(429, "${problem}"))?
  http.empty()
}
```

The program makes `logins` once where it starts, with `Rate.new(most: 5, each: Duration.minutes(15))`. `logins.wait(name)` waits for its turn instead, as for a service that takes ten requests in a second. For a limit on how many run at the same time, use a lock with places: `Lock.new(at_most: 5)`.

### Not the Same Again
`Cache` of `std/async/cache` keeps values in memory, here a thousand books for a minute. If a hundred requests ask for the same book at the same time, the shop is asked once:

<!-- with
import std/async (Async)
import std/encoding (Codec)
import std/net/http (Client, Http, HttpError)
import std/time (Clock, Duration)
type Book = { id: u32, title: String } deriving (Codec)
-->
```ml
import std/async/cache (Cache)

fn book(books: Cache[u32, Book, HttpError], shop: Client, id: u32) -> Book does Http, Async, Clock, Fail[HttpError] {
  books.get(id) { shop.get("/books/${id}")?.read_json()? }?
}

fn main() {
  let books: Cache[u32, Book, HttpError] = Cache.new(most: 1000, lives: Duration.minutes(1))
  let shop = Client.new("https://shop.example.com/api")
  match book(books, shop, 7) {
    Ok(book) => print_line(book.title)
    Err(error) => print_line("${error}")
  }
}
```

The type of the cache names what can go wrong. A failure is not kept, so the next one who asks tries again. After a change, `books.remove(7)` takes the old value away, also if somebody loads it at that moment.

## Answering Requests
A web service is a function that gets a request and gives an answer. It looks at the method and the path with `match`. `http.serve` runs it in a task of its own for each request, so a slow one does not hold up the others:

```ml
import std/encoding (Codec)
import std/net/http (Refusal, Request, Response, path)

type Order = { id: u32, item: String } deriving (Eq, Debug, Codec)
type NewOrder = { item: String, count: i32 } deriving (Codec)

effect Orders {
  fn find(id: u32) -> Option[Order]
  fn place(order: NewOrder) -> Order
}

fn answer(request: Request) -> Response does Orders, Fail[Refusal] {
  match (request.method, request.path()?) {
    (Get, path"/orders/${id}") => find(http.part(id)?)?
    (Post, path"/orders") => place(request.read_json()?)
    (_, path"/orders") => http.only(request, [Post])
    (_, path"/orders/${_}") => http.only(request, [Get])
    _ => http.not_found()
  }
}

fn find(id: u32) -> Response does Orders, Fail[Refusal] {
  http.json(Orders.find(id).ok_or(http.refusal(404, "there is no order ${id}"))?)
}

fn place(order: NewOrder) -> Response does Orders {
  http.json(Orders.place(order), status: 201)
}
```

`path"/orders/${id}"` reads an address in a pattern, and writes one everywhere else. `${id}` is always one step between two `/`, whatever is in it: `a/b` is written as `a%2Fb` and read as `a/b`, so no value from outside leads elsewhere. The first arm that matches answers, so `/orders/new` goes before `/orders/${id}`, or the compiler says that it is never used. An address with `//` or `..` in it is refused before any arm is tried, and a `/` at the end says nothing. `request.raw_path()` is the path as it came, for a log. Do not decide by it: `/%61dmin` is `/admin` too.

`http.part(id)` reads a step as the type that the program asks for, and `http.not_found()` is 404. `http.only` answers 405 with the methods that an address has; without such an arm, the answer is 404. Write `_` for the method only where the function that you call looks at it: otherwise a link can do what only a `Post` may.

`read_json`, `read_query`, and `read_form` read a record. A name that is there twice is an array, and a mistake where the type takes one value. What does not fit is answered with status 422, or 400 for a query, and every mistake:

```json
{"title":"Unprocessable Content","status":422,"detail":"the body of `POST /orders` cannot be read from JSON","mistakes":[
  {"at":["item"],"problem":"the field is missing"},
  {"at":["count"],"problem":"expected a whole number, found a string"}]}
```

A `Refusal` is a failure that becomes an answer. `http.refuse(409, "it is sold")` ends the function with one, and `ok_or(refusal)?` fails with one if an `Option` is empty. Any other failure in the function gives status 500, or 503 if it goes away again, as when the database does not answer. There can be six kinds of them: `does Files, Database, Fail[Refusal], Fail[FileError], Fail[DatabaseError]`. A failure of your own says with `CanRetry` which it is, and an empty `impl CanRetry for OrderError {}` stands for 500. Its text goes into the [log](#logs-numbers-and-traces) and not to whoever asked, and the server goes on. An answer that you make yourself from a failure can keep it for the log: `http.refusal(502, "the bank does not answer").with_cause("${error}")`. A request with `HEAD` comes as `Get`, and the server leaves the body of the answer out.

What comes from outside has limits without a setting: 2 MiB for a body, which `most_bytes` of `http.serve` changes, 64 KiB for the headers, and times after which a client that sends too slowly is cut off. Behind a proxy, tell `http.serve` its address, as in `proxies: ["10.0.0.0/8"]`. Then `request.client_address()` is that of the person, and nobody else can write one.

A test asks the service without a server:

<!-- goes on -->
```ml
test "an order is found, or there is none" {
  let ask = fn(url) {
    handle http.answer(answer, Request.new(Get, url)) {
      Orders.find(id) => resume(if id == 7 { Some(Order { id, item: "tea" }) } else { None })
      Orders.place(new) => resume(Order { id: 8, item: new.item })
    }
  }
  assert(ask("/orders/7").read_text()? == "{\"id\":7,\"item\":\"tea\"}")
  assert(ask("/orders/8").status == 404 && ask("/orders/x").status == 404)
  assert("${path"/orders/${"a/b"}"}" == "/orders/a%2Fb")
}
```

### Pages Without a Script
A service can write HTML itself, such as a page for signing in. `html"..."` makes it out of text and values, as `sql"..."` makes a query:

```ml
import std/net/http (Request, Response)
import std/text/html (Html)

fn frame(title: String, content: Html) -> Html {
  html"""
    <!doctype html>
    <title>${title}</title>
    <h1>${title}</h1>
    ${content}
    """
}

fn hello(request: Request) -> Response {
  let who = request.query("who").unwrap_or("you")
  let fruits = ["pears", "plums"].map(fn(name) html"<li>${name}</li>")
  http.html(frame("Hello ${who}", html"<ul>${fruits}</ul>"))
}

test "a name is only text" {
  let page = hello(Request.new(Get, "/?who=<script>"))
  assert(page.read_text()?.contains("<h1>Hello &lt;script&gt;</h1>"))
}
```

A value is always text, whatever is in it, and an `Html` stays as it is, so a page is put together from pieces. A value goes into the text of an element or into an attribute between quotes. In other places, such as inside of `<script>`, no value is safe, and the template panics the first time it is used, so a test finds it. A script reads a value from an attribute such as `data-price="${price}"`.

`http.html` takes nothing but an `Html`. A page that is text already, such as a file, is `html.trusted(text)`: write that only for text that nobody else can change. A page that does something in the browser is made with [`std/web/page`](6-pages.md).

### Around the Answers
What stands before the `match` with `with` goes around all answers, also around 404 and 405. In an arm, it goes around this one. Such a function can also handle an effect, which is how the code behind it learns who asks:

```ml
import std/net/http (Refusal, Request, Response, path)
import std/net/http/around

effect Caller { fn name() -> String }

fn answer(request: Request) -> Response does Fail[Refusal] {
  with around.secure_headers
  with around.cors(request, ["https://shop.example.com"])

  match (request.method, request.path()?) {
    (Get, path"/me") => {
      with signed_in(request)?
      http.text("you are ${Caller.name()}")
    }
    _ => http.not_found()
  }
}

fn signed_in[E](
  request: Request,
  body: fn() -> Response does (Caller, E),
) -> Response does Fail[Refusal], E {
  let name = request.cookie("session").ok_or(http.refusal(401, "sign in first"))?
  handle body() { Caller.name() => resume(name) }
}
```

`around.timeout` is a time limit, `around.compressed(request)` sends text in fewer bytes, `around.cached` lets browsers keep answers, and `around.rate_limit` refuses too many requests of one person. `static.file(request, folder, rest.steps())?` answers with a file.

### Several Small Services
`${..rest}` takes all that is left, and is a path again. So each part of a service can be a function of its own that does not know where it is:

```ml
import std/net/http (Path, Refusal, Request, Response, path)
import std/net/http/around

/// In `orders.ast`. `at` is where the orders are, for links.
fn orders(request: Request, path: Path, at: Path) -> Response does Fail[Refusal] {
  match (request.method, path) {
    (Get, path"/") => http.redirect("${at.join(path"/new")}")
    (Get, path"/${id}") => http.text("order ${id}")
    _ => http.not_found()
  }
}

fn admin(path: Path) -> Response does Fail[Refusal] {
  match path {
    path"/people" => http.text("everybody")
    _ => http.not_found()
  }
}

fn is_admin(name: String, password: String) -> Bool {
  name == "ada" && password == "tea"
}

fn answer(request: Request) -> Response does Fail[Refusal] {
  match request.path()? {
    path"/orders/${..rest}" => orders(request, rest, path"/orders")?

    path"/admin/${..rest}" => {
      with around.basic_auth(request, is_admin)?
      admin(rest)?
    }

    _ => http.not_found()
  }
}

test "one part, without a server and without the others" {
  let answer = orders(Request.new(Get, "/"), path"/7", path"/shop")?
  assert(answer.read_text()? == "order 7")
}

test "nobody gets into the area without signing in" {
  let refused: Result[Response, Refusal] = answer(Request.new(Get, "/admin/people"))
  assert(refused.map_err(fn(refusal) refusal.status).err() == Some(401))
}
```

`path"/orders/${..rest}"` matches `/orders` too, with `/` as the rest. What stands before a part, such as the sign-in, holds for all of its addresses, also for those that somebody adds later. If a part says `http.not_found()`, that is the answer: the arms after it are not tried.

## Keeping Data
What a server remembers between requests comes from an effect whose handler is around `serve`, so all requests share it. The answers here are `visit 1`, `visit 2`, and so on:

```ml
import std/net/http (Request, Response)
import std/observe/log

effect Visits { fn next() -> i32 }

fn answer(_request: Request) -> Response does Visits { http.text("visit ${Visits.next()}") }

fn main() {
  with log.to_standard_error
  let mut visits = 0
  handle http.serve("127.0.0.1:8080", answer)? {
    Visits.next() => {
      visits += 1
      resume(visits)
    }
  }
}
```

The type of `http.serve` has the effect `Log`, because a server has something to say: that it listens, and why a request failed. `with log.to_standard_error` in `main` says once where all of that goes, also for the rest of the program. A server that nobody wants to hear has `with log.ignored` in this place.

### When Saving Fails
A clause can fail, for example because the disk is full. Without more, the failure goes to where the handler stands. That is around `http.serve`, so one failed save ends the whole service. Let the operation fail instead: declare the failure in the effect, and resume with the `Result` in the clause. Then only the request that wanted to save gets status 503, or 500 if saving again would not help:

```ml
import std/net/http (Refusal, Request, Response, path)
import std/observe/log
import std/system/files (FileError, Files)

effect Notes {
  fn add(note: String) -> Unit does Fail[FileError]
}

/// Runs `body` with notes in the file at `path`.
fn notes_in_file[T, E](path: String, body: fn() -> T does (Notes, E)) -> T does Files, E {
  let mut notes = files.read_text(path).unwrap_or("")
  handle body() {
    Notes.add(note) => {
      let changed = "${notes}${note}\n"
      let saved = files.write_text(path, changed)
      if saved.is_ok() { notes = changed }
      resume(saved)
    }
  }
}

fn answer(request: Request) -> Response does Notes, Fail[Refusal], Fail[FileError] {
  match (request.method, request.path()?) {
    (Post, path"/notes") => {
      Notes.add(request.query("note").unwrap_or("nothing"))?
      http.empty()
    }
    _ => http.not_found()
  }
}

fn main() {
  with log.to_standard_error
  with notes_in_file("notes.txt")
  http.serve("127.0.0.1:8080", answer)?
}

test "a failed save is a failure of the one who saves" {
  with files.in_memory(failing: [("notes.txt", Other("the disk is full"))])
  with notes_in_file("notes.txt")
  assert(Notes.add("tea").is_err())
}
```

`resume(save(...))` is the short form when there is nothing to do between. [`examples/projects_board`](../examples/projects_board) keeps accounts and projects in one file this way. For more than a small file, take [SQLite](#sql-databases).

## Running a Service
`asterion build shop` writes one executable, `shop/dist/shop`. Copy it to a server; nothing else has to be installed. In a container or for others, it has to listen at `0.0.0.0:8080`, because `127.0.0.1` is only the machine itself.

**It ends** when it gets `SIGTERM`, as from systemd, Docker, or Kubernetes, or Ctrl-C. `http.serve` then takes no more connections, and the requests that run have up to 10 seconds to end. Web sockets and events over time are ended at once, because their clients connect again. After that, what still runs is cancelled, and all `defer` expressions run, also those of `main`: a transaction is taken back. A second Ctrl-C waits for nothing. `docker stop` ends a program by force after 10 seconds, so give it a little more: `docker stop -t 15 shop`.

**Kubernetes and load balancers** ask how it is. Give it two addresses: `(Get, path"/health/live") => http.alive()` answers as long as the program answers at all, and `(Get, path"/health/ready") => http.ready(check)?` if `check` returns, which asks the database, for example.

A new version replaces the old one without a failed request only if nobody sends the old one any more when it stops. Kubernetes tells a program to stop and those that send to it at the same moment, so let it wait a little first. The image has no shell and no `sleep`, but Kubernetes can wait by itself:

```yaml
containers:
  - name: shop
    image: ghcr.io/acme/shop:1.4.0
    securityContext: { readOnlyRootFilesystem: true, runAsNonRoot: true }
    readinessProbe: { httpGet: { path: /health/ready, port: 8080 } }
    livenessProbe: { httpGet: { path: /health/live, port: 8080 } }
    lifecycle: { preStop: { sleep: { seconds: 5 } } }
```

The five seconds and the ten in which requests can end fit into the 30 that Kubernetes gives a program.

**Behind a proxy** such as nginx, the service sees the requests of the proxy. nginx sends its own address as the `host` unless it is told otherwise, and then the service takes each form and each web socket of its own pages for one of another site. These lines give it all that it needs, and send events at once and not when a buffer is full:

```nginx
location / {
  proxy_pass http://127.0.0.1:8080;
  proxy_http_version 1.1;
  proxy_set_header Host $http_host;
  proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
  proxy_set_header Upgrade $http_upgrade;
  proxy_set_header Connection $connection_upgrade;
  proxy_buffering off;
}
```

`$connection_upgrade` is `map $http_upgrade $connection_upgrade { default upgrade; '' ''; }` beside the server. HAProxy, Caddy, and Traefik send the `host` as it came, and need nothing for events and web sockets. A connection without a request stays open for 620 seconds, longer than these keep theirs. For Envoy, which keeps one for an hour, set its `idle_timeout` to less, or `idle` of `http.serve` to more.

**Two copies behind nginx** are replaced one after the other without a lost request, with these lines and `proxy_pass http://shop`:

```nginx
upstream shop {
  server 127.0.0.1:8081 fail_timeout=1s;
  server 127.0.0.1:8082 fail_timeout=1s;
  keepalive 16;
}
```

Send `SIGTERM` to one, start its new version, and wait until `/health/ready` answers and three more seconds. nginx sends nothing to a copy that failed for as long as `fail_timeout`, which is 10 seconds without the line. If the second copy stops within this time, it has none left and answers 502.

**While both versions run,** each reads what the other one writes:
- A record that gets a field: `Option[..]` for the first version that has it, because the old one does not write it. A field that is not known is left out when it is read. To rename a field in the code only, keep its name outside: `title as "name": String`.
- A sum type that gets a variant: the old version cannot read it. Let a version that reads it go first, and one that writes it after that, or end the type with `| Other(String) as _` from the start.
- A migration only adds, and a new column can be `null` or has a default, because the old version writes rows without it.
- `redis.cached` makes a value again that it cannot read. What a session keeps is `None` then, and the person stays signed in.
- `asterion api check` says which changes of an API an open page cannot use. With another version, the page asks people to load it again, and what they typed stays until they do.

**A panic ends one request.** If the function that answers runs into a bug, such as `items[9]`, that request gets the status 500 and nothing about why. Its `defer` expressions run, its locks are free, and a transaction that it began is taken back. The server goes on, and the log says what happened:

```text
2026-12-24T19:31:52.004000Z ERROR request panicked method=GET path=/share/0 status=500 failure="division by zero" calls=["src/main.ast:8 in share","src/main.ast:16 in main"]
```

What the request changed before that stays, unless it was in a transaction: a line in a file, or the first of two operations of a handler. So make one operation, or one transaction, of what belongs together.

**A client that ends its side of the connection** after its request, as `nc -N` and some checks of load balancers do, looks like one that went away. It gets an answer that begins within a tenth of a second, and a slower one is cancelled. So let such a check ask `/health/live`.

**A calculation keeps a processor core.** A request that waits, as for a database, holds up nobody. One that calculates for seconds holds up nobody either while another core is free, but if as many of them run as there are cores, all others wait, `/health/live` too. `async.check()` in the loop of a long calculation lets the others go first, and ends it if nobody wants the answer any more.

**It has to be started again** by something else when it ends. That happens when a handler *around* the server panics, because all requests use the variables of that handler, and when the program runs out of stack or memory. With systemd, this file in `/etc/systemd/system/shop.service` does it, and starts the service with the machine:

```ini
[Service]
Type=notify
ExecStart=/srv/shop/shop
Restart=always
User=shop
WorkingDirectory=/srv/shop
Environment=SHOP_ADDRESS=127.0.0.1:8080
EnvironmentFile=/etc/shop.env
LimitNOFILE=65536
NoNewPrivileges=yes
ProtectSystem=strict
ReadWritePaths=/srv/shop
PrivateTmp=yes
MemoryDenyWriteExecute=yes

[Install]
WantedBy=multi-user.target
```

`sudo systemctl enable --now shop` starts it, and `journalctl -u shop` shows what it wrote. With `Type=notify`, systemd starts what needs the service only when its first server listens, which the program says itself. The lines from `NoNewPrivileges` on are walls around the program, for a day on which somebody finds a hole in it: it can write only into its folder. A program needs none of what they forbid, unless it starts others that do. Put keys and passwords into `/etc/shop.env`, which only root can read, with lines such as `SHOP_KEY=...`. [Settings](1-language.md#settings) reads all of them into a record.

`kill -QUIT` with the number of the process, or Ctrl-\\ in its terminal, writes what each task waits for, and the service goes on.

### An Image
Many servers run programs from **images**: a program packed with the files it needs. `asterion build --image` writes one as a file, without Docker:

```text
$ asterion build --image shop
wrote shop/dist/shop.tar
it is the image shop:1.4.0 for linux/amd64
its root certificates are those in /etc/ssl/certs/ca-certificates.crt
load it with: docker load --input shop/dist/shop.tar
start it with: docker run --read-only --cap-drop ALL --publish 8080:8080 --env DATABASE_URL=... shop:1.4.0
```

There is nothing in it but the program, the files that the package names, and the root certificates. There is no shell, and the program does not run as root. What it needs is in its `asterion.toml`:

```toml
[image]
files = ["templates"]
ports = [8080]
environment = ["SHOP_ADDRESS=0.0.0.0:8080", "DATABASE_URL"]
```

- The program is started in the folder that has `files`, so `templates/page.html` is found as with `asterion run`.
- A variable without a value has to be set by whoever starts the image. Never give a password a value here: everybody who has the image can read it.
- A program that writes files needs a folder from outside, such as `--volume /srv/shop:/data`, which the user 65532 may write to.
- `name = "ghcr.io/acme/shop"` is another name than that of the package. The version is the tag.
- `docker run --restart always` starts it again after it ended.

**If you give a program to others**, as a file or as an image, the licenses of what is in it go along: it contains code of other authors, and most of them ask for that. The texts are `LICENSES.txt` and `LICENSES-RUST.html` in the archive of the [release](https://github.com/jonmest/asterion/releases) that built it. A program that stays on your own machines needs nothing.

`asterion build --image` for a page with its service, such as `examples/projects_board`, gives one image with both.

## SQL Databases
`std/database` asks a database in SQL. Code has the effect `Database`, and `main` decides which one it is. `sqlite.database` takes a file, so there is no server to run. A small service needs nothing else:

```ml
import std/database (Database, DatabaseError, FromRow, Migration, sql)
import std/database/sqlite

type Order = { id: i64, customer: String, note: Option[String] } deriving (FromRow)

fn tables() -> Array[Migration] {
  let orders = "create table orders (id integer primary key, customer text not null, note text) strict"
  [Migration { name: "1-orders", sql: orders, runs: InTransaction }]
}

fn orders_of(customer: String) -> Array[Order] does Database, Fail[DatabaseError] {
  database.query(sql"select id, customer, note from orders where customer = ${customer} limit 100")?
}

fn move_order(id: i64, customer: String) -> Unit does Database, Fail[DatabaseError] {
  database.transaction {
    let count = database.execute_count(sql"update orders set customer = ${customer} where id = ${id}")?
    if count == 0 { Fail.raise(DatabaseError.NoRow) }
  }?
}

fn main() {
  with sqlite.database("shop.db")?
  database.migrate(tables())?
  database.execute(sql"insert into orders (customer) values (${"Ada"})")?
  print_line("${orders_of("Ada")?.len()} orders")
}

test "an order moves to somebody else" {
  with sqlite.in_memory
  database.migrate(tables())?
  database.execute(sql"insert into orders (id, customer) values (7, ${"Ada"})")?
  move_order(7, "Ben")?
  assert(orders_of("Ben")?.len() == 1)
}
```

**Asking.** A value in `${}` goes to the database apart from the text, so no input can change what a statement does. A query in `${}` becomes a part of the new one.
- `database.query` gives all rows, `query_one` one, and `query_optional` perhaps one. What a row is read as stands at the left: `let count: i64 = database.query_one(sql"select count(*) from orders")?`, or a tuple, or a record with `deriving (FromRow)`, whose fields are the columns with their names. For a column called `end`, write `ends_at as "end": Time`.
- All rows are in memory, up to 256 MiB, so a table that grows needs a `limit`. `database.query_stream` gives any number, one after the other, as below.
- An array of values is `where id in (${Query.list(ids)})`. Conditions that come and go are an array of queries and `Query.join(conditions, sql" and ")`.
- `type Status = Open | InProgress deriving (ToSql(names: "snake_case"), FromColumn(names: "snake_case"))` is a column with the text `open` or `in_progress`, or an enum of PostgreSQL. A page can use such a type too, so write it once, in a package for both targets.

```ml
import std/database (Database, DatabaseError, FromRow, sql)

type Sale = { item: String, cents: i64 } deriving (FromRow)

/// All sales together, of which about 1 MiB is in memory at a time.
fn total() -> i64 does Database, Fail[DatabaseError] {
  let mut cents = 0
  for sale: Sale in database.query_stream(sql"select item, cents from sales")? {
    cents += sale.cents
  }
  cents
}
```

**Changing.** `database.execute` runs a statement, and `execute_count` also says how many rows it changed. `database.insert_all("sales", sales)` adds any number of records with `deriving (ToRow)`, all or none.
- `database.transaction` keeps all changes at its end, or takes them back if the block fails or is stopped. A broken rule of a table is `Violated`, with the name of the constraint. A value that the database cannot keep, such as a text that is too long, is `BadInput`. It often comes from whoever asked, so a service answers both with 409 or 400, and not with 503 as when the database is away.
- A failure says whether something was kept: nothing after `NotConnected`, `Conflict`, and `TimedOut`, and after `ConnectionLost` nobody knows. After `NotConnected` and `Conflict`, `async.retry { database.transaction { ... }? }?` does the whole transaction again. If a machine loses its network in the middle of a transaction, the server takes it back after about a minute, and its locks are free. A program that tries again after `ConnectionLost` needs a key that makes the second time harmless, as `on conflict do nothing` does.
- `database.migrate` applies each migration once, and `Migration.from_files` makes them of `.sql` files such as `0007-shops-by-name.sql`. Each is a transaction. For a statement that cannot be in one, such as `create index concurrently`, the code says so: `runs: OneByOne` in a `Migration`, or `Migration.from_files(files, one_by_one: ["0007-shops-by-name"])`. A table of SQLite ends with `strict`, so that a column takes only values of its type. The program from before can still be running, or be started again, so a migration only adds. What nobody uses any more goes in a later one.

For **PostgreSQL**, `main` is different: `with postgres.database(Env.variable("DATABASE_URL")?)?` of `std/database/postgres`, with an address such as `postgres://user:password@host:5432/name`. It uses TLS unless the address ends with `?sslmode=disable`, which is for a server on the same machine. The addresses that hosts such as Neon, Supabase, RDS, and Render show can be used as they are; for a server whose certificate the system does not know, `sslrootcert=<file>` in the address names the file with its authority. `connections: 20` in the call allows more than ten.

A test asks a real server with `with postgres.in_test(tables())`, which gives it a database of its own. The variable `TEST_POSTGRES_URL` says where the server is, and without it the test tells how to start one.

`postgres.listen(url, "jobs")` hears what others send with `notify`, for a queue in a table.

**At night.** `std/database/observed` shows what is slow. `with observed.logged(longest: duration"200ms")` after `postgres.database` writes a warning for each slow statement, and for a transaction that is open for long. It says apart from each other how long a statement ran, and how long it waited because all connections were in use. `observed.measured` does the same for [metrics](#logs-numbers-and-traces), and `observed.traced` for traces. That one stands in the code of a request, after `observed.traced(request)` of `std/net/http/observed`, so that a statement is a part of its request.

[`examples/notes_database`](../examples/notes_database) is a small service with SQLite, and [`examples/orders_database`](../examples/orders_database) one with PostgreSQL and Redis.

## Redis
`std/database/redis` keeps values in Redis or Valkey, which all machines of a service can ask: who is signed in, what was looked up a moment ago, what is waiting to be done.

```ml
import std/database/redis (Redis, RedisError, cmd)
import std/database/redis/sorted_sets
import std/encoding (Codec)
import std/system/env (Env)
import std/time (Duration)

type Visitor = { name: String, visits: i64 } deriving (Eq, Codec)

fn welcome(session: String, name: String) -> i64 does Redis, Fail[RedisError] {
  let visits = redis.increment("visits:${name}")?
  redis.set(
    "session:${session}",
    Visitor { name, visits },
    expires: After(Duration.minutes(30)),
  )?
  let _is_new = sorted_sets.set("most_visits", name, visits.to_f64())?
  visits
}

fn main() {
  with redis.client(Env.variable("REDIS_URL")?)?
  print_line("visit ${welcome("a1", "Ada")?}")
  let visitor: Option[Visitor] = redis.get("session:a1")?
  let length: i64 = redis.ask(cmd"strlen ${"session:a1"}")?
  print_line("${visitor.is_some()} ${length > 0}")
}
```

`expires` says when a value is gone by itself. `cmd` writes every command that has no function. With `redis://`, the connection is not encrypted; use `rediss://` between machines. In a test, `with redis.in_memory` needs no server. It runs no scripts of your own; for them, `with redis.in_test` gives the test a database of a real server, which the variable `TEST_REDIS_URL` names, and without it the test says how to start one.

**A cache:** `redis.cached("book:${id}", After(Duration.minutes(10))) { load(id)? }` gives the value of a key, or makes it once and keeps it. If Redis is away, or if the value cannot be read because a new version of the program has another type, the value is made. `with redis.logged` after `redis.client` writes down when that happens, and which commands were slow or failed.

**What a failure says:** After `NotConnected`, `TimedOut`, and `Rejected`, nothing was changed, but a script that is refused in the middle keeps what it did before. After `ConnectionLost`, nobody knows, so `async.retry` does not try again by itself. A counter can then have counted.

**Work for several programs** is in a stream, and not in a list, from which it is gone when a program takes it and stops. Everybody with the same group shares the entries, and one is done when the code for it has ended:

```ml
import std/async (Async)
import std/database/redis (Redis, RedisError)
import std/database/redis/streams
import std/encoding (Codec)
import std/time (Clock)

type Letter = { to: String, text: String } deriving (Codec)

fn send_all() -> Unit does Redis, Async, Clock, Console, Fail[RedisError] {
  with entry = streams.consume("letters", "mail", set_aside: Some("letters-failed"))?
  let letter: Letter = streams.decode(entry)?
  print_line("to ${letter.to}: ${letter.text}")
}
```

An entry can come twice, for example if the program stops after it sent the letter and before it said so. Code that fails for a reason that goes away is tried again, and what can never work goes to the stream `letters-failed`.

**One program at a time:** `with number = locks.alone("nightly-report")?` of `std/database/redis/locks` lets the code after it run while no other program runs such code. A lock cannot be safe alone, because a machine that stood still can go on after its lock ended. So what the code writes to should keep the largest `number` that it saw, and refuse a smaller one.

Lists, sets, hashes, and sorted sets have modules below `std/database/redis`, and `redis.publish` and `redis.listen` are for messages to whoever is there now. The client needs a server on its own or the address of a proxy. It does not speak to the servers of a cluster, and does not ask a Sentinel.

## DynamoDB
The package [`dynamodb`](../packages/dynamodb) asks DynamoDB, the database of AWS. A record with `Codec` is an item, and `expr` writes conditions and changes. [`examples/links_database`](../examples/links_database) is a whole service with it.

## Files in an Object Storage
A service on several machines keeps the files of its users in an object storage, where each file has a key. `std/cloud/storage` works with every server that speaks the protocol of S3:

```ml
import std/cloud/aws (Credentials)
import std/cloud/storage (About, Storage, StorageError)
import std/system/env (Env)
import std/time (Duration)

fn keep_letter(name: String, letter: String) -> Unit does Storage, Fail[StorageError] {
  storage.put("letters/${name}", letter.to_bytes(), About.new("text/plain"), only: IfAbsent)?
}

fn main() {
  with aws.keys(Credentials.new(Env.variable("STORAGE_KEY")?, Env.variable("STORAGE_SECRET")?))
  with storage.in_s3("https://storage.example.com", "letters", "us-east-1")
  keep_letter("tea.txt", "Dear Ada")?
  print_line(storage.get("letters/tea.txt")?.read_text()?)
  print_line(storage.download_link("letters/tea.txt", Duration.minutes(10))?)
}
```

With `only: IfAbsent`, `put` fails with `Changed` if the key is taken. `write` and `get_stream` are for files that are larger than the memory, and `put_file` and `get_file` for those on the disk. A link lets a browser read or write one object for some time, so that large files do not pass through the service.

During development, `with storage.in_folder("photos")` keeps the objects as files in place of the two lines with `with`, and `with storage.in_memory` is for tests. On a machine of AWS, `with aws.machine_keys?` finds the keys of its role. [`examples/photo_album`](../examples/photo_album) uses all of this.

## Passwords and Keys
`std/crypto/passwords` keeps passwords as hashes, which nobody can turn back:

```ml
import std/async (Async)
import std/crypto/passwords
import std/system/random (Random)

effect Accounts {
  fn hash_of(name: String) -> Option[String]
  fn keep(name: String, hash: String) -> Unit
}

fn sign_up(name: String, password: String) -> Unit does Accounts, Random, Async {
  Accounts.keep(name, passwords.hash(password))
}

fn is_right(name: String, password: String) -> Bool does Accounts, Async {
  passwords.matches(password, Accounts.hash_of(name))
}
```

`matches` also takes `None`, for a name that does not exist, and is then as slow as for a wrong password. So nobody can find out from the time which names exist. `passwords.needs_new(hash)` says that a hash was made with less work than new ones have.

A `Key` of `std/crypto` seals bytes, so that only who has the key can read or change them:

```ml
import std/crypto (Key)
import std/system/random (Random)

fn main() -> Unit does Random, Console {
  let key = Key.new()
  let sealed = key.seal("a letter".to_bytes(), bound: "customer 7")
  let opened = key.open(sealed, bound: "customer 7")
  print_line("${opened == Some("a letter".to_bytes())}")
}
```

`bound` says what the bytes belong to, so that nobody can put the sealed letter of one customer in the place of another one. `key.derive("cookies")` makes another key for each purpose out of one.

**A key for a service** is 32 random bytes, written in base64. This makes one:

```sh
openssl rand -base64 32
```

Put it into the environment, and never into the code. The program reads it at its start:

<!-- with
fn _read() -> Key does Env, Fail[String] { key()? }
-->
```ml
import std/crypto (Key)
import std/system/env (Env)

fn key() -> Key does Env, Fail[String] {
  let text = Env.variable("SHOP_KEY").ok_or("set SHOP_KEY")?
  Key.parse(text).map_err(fn(error) "SHOP_KEY: ${error}")?
}
```

A text that is not a key says why, as in `SHOP_KEY: a key needs 32 bytes, but this has 24`. With [settings](1-language.md#settings), a field `key: Key` reads it, and neither a log nor `echo` shows it.

**To change the key**, put the new one in front of the old one, with a `,` between them: `SHOP_KEY="<new>,<old>"`. The first one seals, and each of them opens. When nothing is left that the old one sealed, take it away. No code changes.

**A large file** is sealed as it passes, with one part of it in memory:

```ml
import std/crypto (Key, KeyError)
import std/system/files (FileError, Files)
import std/system/random (Random)

fn back_up(key: Key) -> Unit does Files, Random, Fail[FileError] {
  with file = files.write("orders.sealed")?
  for part in key.seal_stream(files.parts("orders.db"))? { file.write(part)? }
}

fn restore(key: Key) -> Unit does Files, Fail[FileError], Fail[KeyError] {
  with file = files.write("orders.db")?
  for part in key.open_stream(files.parts("orders.sealed"))? { file.write(part)? }
}
```

If somebody changed the file or cut its end off, `restore` fails, and the old `orders.db` stays.

`crypto.digest(Sha256, bytes)`, `crypto.hmac(Sha256, key, bytes)`, and `crypto.is_same` are for what others ask for, such as the signature of a webhook. `std/crypto/keys` signs with a pair of keys, and reads and writes the files of OpenSSL.

## Signing In
`std/web/sessions` says who is signed in. `with sessions.in_cookie` around the answers gives them the effect `Session[T]`, where `T` is what the program keeps with a session, or `Unit` for nothing more than the person:

```ml
import std/crypto (Key)
import std/net/http (Refusal, Request, Response, path)
import std/system/random (Random)
import std/time (Clock)
import std/web/sessions (Session, SessionSettings)

fn answer(request: Request, key: Key) -> Response does Clock, Random, Fail[Refusal] {
  with sessions.in_cookie(SessionSettings.new(key), request)
  match (request.method, request.path()?) {
    (Get, path"/me") => me()
    (Post, path"/leave") => leave()
    _ => http.not_found()
  }
}

fn me() -> Response does Session[Unit] {
  match Session.current() {
    Some(found) => http.text("you are ${found.person}")
    None => http.redirect("/in")
  }
}

fn leave() -> Response does Session[Unit] {
  Session.stop()
  http.redirect("/")
}
```

`Session.start(person)` signs somebody in, after a password was right. `Session.keep(value)` keeps something with the session, also for a visitor who is not signed in, such as a basket, and `Session.data()` gives it back. A session ends after 7 days without a request, and after 30 days in all, unless `SessionSettings.new` says something else.

`in_cookie` keeps everything in a cookie that only the service can read, with [the key of the service](#passwords-and-keys), which `openssl rand -base64 32` makes. `sessions.in_store` keeps sessions in a store, so that one is over at once when somebody signs out, `SessionStore.remove_all(person)` signs a person out everywhere, and two tabs that put something into the basket at the same time lose nothing. Which store it is stands in `main`, and the routes stay as they are:

| In `main` | Where they are |
|---|---|
| `with sessions.in_database` | A table, which `sessions.postgres_migration()` or `sessions.sqlite_migration()` makes |
| `with sessions.in_redis` | Redis or Valkey |
| `with sessions.in_memory` | This process, for a test and for a service with one machine |

A store that does not answer ends one request with the status 503, and not the service.

The function that takes a form begins with `sessions.check_form(request)?`, and the page has `Session.form_token()` in a hidden field `form_token`. So no other site can send the form for the person. `with around.same_site(request)` does it without a field, where no proxy changes the headers.

`std/web/oauth` signs people in with an account at Google, Microsoft, GitHub, Apple, a Keycloak of your own, or another provider of OpenID Connect:

```ml
import std/core/secret (Secret)
import std/crypto (Key)
import std/net/http (Refusal, Request, Response, path)
import std/system/random (Random)
import std/time (Clock)
import std/web/oauth (App, OAuth, Provider)
import std/web/oauth/sign_in (SignIn)
import std/web/sessions (Session)

fn google(id: String, secret: Secret[String], key: Key) -> SignIn {
  let app = App.new(Provider.google(), id, secret: Some(secret))
  SignIn.new(app, "https://shop.example.com/in/back", key)
}

fn answer(
  request: Request,
  google: SignIn,
) -> Response does OAuth, Clock, Random, Session[Unit], Fail[Refusal] {
  match request.path()? {
    path"/in" => sign_in.start(google, request).map_err(sign_in.refusal)?
    path"/in/back" => {
      with found = sign_in.finish(google, request)
      match found {
        Ok(found) => {
          Session.start(found.person.key())
          http.redirect(found.to)
        }
        Err(Cancelled) => http.redirect("/")
        Err(problem) => Fail.raise(sign_in.refusal(problem))
      }
    }
    _ => http.not_found()
  }
}
```

A link to `/in?to=/orders` leads to the provider and back to `/orders`. The provider needs `https://shop.example.com/in/back` in its list. `main` writes `with oauth.client` around the server. `person.key()` says who somebody is; an e-mail address does not, because it can go to somebody else. In a test, and in `main` while you develop, `with pretend.oauth([there])` of `std/web/oauth/pretend` is the provider.

## Tokens
An API for other programs puts `bearer.required` around its answers. Each says what it needs, and who asks is in `Bearer.access()`:

```ml
import std/net/http (Refusal, Request, Response, path)
import std/time (Clock)
import std/web/oauth (OAuth, Provider)
import std/web/oauth/bearer (Bearer, Guard)

fn place() -> Response does Bearer, Fail[Refusal] {
  bearer.needs("orders:write")?
  http.text("for ${Bearer.access().subject.unwrap_or("nobody")}", status: 201)
}

fn guard() -> Guard {
  Guard.new(Provider.openid("https://id.example.com"), "https://orders.example.com")
}

fn answer(request: Request) -> Response does OAuth, Clock, Fail[Refusal] {
  with bearer.required(guard(), request)?
  match (request.method, request.path()?) {
    (Post, path"/orders") => place()?
    _ => http.not_found()
  }
}
```

The other side gets its tokens with `std/web/oauth/tokens`: `with tokens.sent_to(TokenService.new(app, address, scopes: ["orders:read"]))` puts one on every request to that address, and gets a new one before it ends. A program for the command line uses `tokens.on_device`, which shows a code and waits until the person agreed in a browser.

What a provider gave for a person is `found.tokens`. `tokens.renewed(app)?` gives them back, or new ones if they end soon. They are secrets, so `tokens.seal(key)` makes the text to keep in a session of a store or in a table, and `Tokens.open(text, key)` reads it.

`std/crypto/jwt` makes and checks signed tokens (JWT) without a provider:

```ml
import std/crypto/jwt (Claims, TokenError, TokenKey)
import std/system/random (Random)
import std/time (Clock, Duration)

fn made(name: String, key: TokenKey) -> String does Clock, Random {
  jwt.sign(Claims.new(name, "board", Duration.minutes(10)), key)
}

fn who(text: String, key: TokenKey) -> Option[String] does Clock, Fail[TokenError] {
  jwt.check(text, [key], "board")?.subject
}
```

`TokenKey.signing(key, "accounts")` makes the key of a `PrivateKey` and the name of who signs. The key says the algorithm, never the token, and `check` takes only tokens that name this issuer and this audience and that have not ended. `TokenKey.to_json([key])` is what others need to check them.

## Logs, Numbers, and Traces
Code that logs has the effect `Log`, and `main` decides where the entries go:

```ml
import std/observe/log (Field, Log)

fn place(item: String, count: i32) -> Unit does Log {
  log.info("order placed", fields: [Field.new("item", item), Field.new("count", count)])
}

fn main() {
  with log.to_standard_error
  with log.fields([Field.new("shop", "Lund")])
  place("tea", 2)
}
```

In a terminal, that is `2026-12-22T08:57:16.004000Z INFO order placed shop=Lund item=tea count=2`. Anywhere else, it is a line of JSON. The levels are `log.debug`, `log.info`, `log.warning`, and `log.error`, and `log.to_standard_error(least: Debug)` writes all of them. What changes from entry to entry belongs into a field and not into the message, so that entries can be found, and so that the same mistake is seen as the same. A field takes any value with `Debug`, also a whole record: `Field.new("order", order)` is an object in the JSON. A `Secret` in it is written as `***`.

A warning or an error that comes more than a hundred times in a second is left out from then on, and one line says how often it came. If nobody reads the log, lines are lost and the service goes on.

**What the library has to say** is there too: `http.serve`, `grpc.serve`, `tcp.serve`, `kafka.client`, and `postgres.database` write into the same log, and have `Log` in their types. No request and no message waits for it. A log somewhere else is a handler of your own:

```ml
import std/net/kafka (Kafka)
import std/observe/log (Log)

/// Writes warnings and errors into a topic, and everything to the standard error.
fn alarms[T, E](body: fn() -> T does (Log, E)) -> T does Kafka, Log, E {
  handle body() {
    Log.write(entry) => {
      if entry.level >= Warning {
        let _ = kafka.send(kafka.text("alarms", entry.message))
      }
      resume(Log.write(entry))
    }
  }
}
```

It stands in `main` after `kafka.client`, whose own entries go to the log around it. So a server of Kafka that is away is no reason to write to Kafka.

`std/observe/metrics` counts and measures for Prometheus, which reads `Metrics.text()`:

<!-- with
fn _answered(request: Request) -> Response does Metrics, Fail[Refusal] { answer(request)? }
-->
```ml
import std/net/http (Refusal, Request, Response, path)
import std/observe/metrics (Counter, Metrics)

let orders: Counter = Counter.new("orders_total", "Orders placed.", labels: ["item"])

fn answer(request: Request) -> Response does Metrics, Fail[Refusal] {
  match request.path()? {
    path"/metrics" => http.text(Metrics.text())
    _ => {
      orders.count(labels: ["tea"])
      http.text("placed", status: 201)
    }
  }
}
```

A label is for something with few values. If it gets more than 2000, the rest is counted together, so that nobody can fill the memory from outside.

`std/observe/trace` says which parts the work for a request has and how long each took: `with trace.span("ask the stock")` makes the rest of a block a part. `observed.traces_sent` in `main` sends all of them to a collector of OpenTelemetry, and `trace.ignored` to nobody.

`std/net/http/observed` has a function of each kind for the code of one request. This traces each request, writes a line about it, and measures it:

<!-- from: examples/orders_database/src/main.ast -->
```ml
with observed.traced(request)
with observed.logged(request)
with observed.measured(request)
with statements.traced
with redis.traced
answer_orders(request, settings)?
```

`observed.named` says which kind of request it is, for the measurements and the traces: `(Get, path"/orders/${id}") => observed.named("/orders/:id") { find(http.part(id)?)? }`. It is always the same text for one kind, and never the path itself, because each name is kept. In [small services](#several-small-services) each says what it knows: with `named("/orders")` around the small one and `named("/:id")` in it, the name is `/orders/:id`.

All entries of its code have the trace and the number of the request, which is its header `request-id` if it has one. A request that fails or panics is one entry with the field `failure`, and the server writes no second one. `with observed.calls_traced` does the same for the requests that the program sends, so that the trace goes on in the service that it asks. `statements` is `std/database/observed`, imported with `as` because this program has two modules `observed`; its `traced` makes a part of each statement. Both stand after `observed.traced(request)` and not in `main`, where nothing says which request a call or a statement belongs to.

`std/observe/inspect` shows what a running program does: a profile of the processor and of the memory, for `go tool pprof` and speedscope, and the list of tasks. These show the insides of the service, so only you may ask for them, as at an address that only this machine can reach:

```ml
import std/net/http (Refusal, Request, Response, path)
import std/observe/inspect (Inspect, InspectError)
import std/time (Duration)

fn look(request: Request) -> Response does Inspect, Fail[InspectError], Fail[Refusal] {
  match request.path()? {
    path"/inspect/processor" => file(Inspect.cpu_profile(Duration.seconds(10))?)
    path"/inspect/memory" => file(Inspect.memory_profile())
    _ => http.text(Inspect.tasks())
  }
}

fn file(bytes: Array[u8]) -> Response {
  http.bytes(bytes, "application/octet-stream")
}
```

## Kafka
Kafka keeps messages in topics, and other programs read them later. `std/net/kafka` sends them:

```ml
import std/encoding (Codec)
import std/net/kafka (Kafka, KafkaError)

type Order = { id: i64, customer: String, sum: i64 } deriving (Codec)

fn place(order: Order) -> Unit does Kafka, Fail[KafkaError] {
  kafka.send(kafka.json("orders", order).with_key(order.customer))?
}
```

`send` waits until every replica has the message. Messages with the same key stay in order. Without a key, a correction can come before the order.

This program reads them, and writes a bill for each into a database:

```ml
import std/database (sql)
import std/database/postgres
import std/encoding (Codec)
import std/net/kafka
import std/observe/log
import std/system/env (Env)

type Order = { id: i64, customer: String, sum: i64 } deriving (Codec)

fn main() {
  with log.to_standard_error
  with kafka.client(Env.variable("KAFKA_SERVERS")?)?
  with postgres.database(Env.variable("DATABASE_URL")?)?
  with received = kafka.consume("billing", ["orders"], set_aside: Some("billing-failed"))?
  let order: Order = received.decode()?
  database.execute(
    sql"insert into bills (id, sum) values (${order.id}, ${order.sum}) on conflict do nothing",
  )?
}
```

- **Programs with the same group share out the messages.** Start it twice, and each gets some of the partitions. The name of the group is where it goes on after the next start, so a new name begins with the oldest message.
- **A message is done when the block has ended for it.** After a crash it comes again, so nothing is lost, but one can come twice. The block has to be safe to repeat: `on conflict do nothing` with the number of the order, and not `sum = sum + ..`.
- **What goes away is tried again.** While the database is away, the message waits for up to 15 minutes (`retry_for`), and nothing of its partition goes before it. The same happens if the block takes longer than a minute (`within`). After an outage that was longer than `retry_for`, look into the topic of `set_aside`: one message of each partition can be there for every 15 minutes, though nothing is wrong with it. After ten, the program stops.
- **What is wrong is set aside.** A message that is no order goes to the topic `billing-failed`, with the reason in its headers. After ten in a row, the program stops, because then it is not the messages that are wrong. Without `set_aside`, it stops at the first one.
- **When the program is asked to stop,** or another one takes a partition over, the blocks that run have 10 seconds to end. Then they are cancelled, and their messages come again. So a block that takes longer is repeated at each deploy.

When it is repaired, send what was set aside to a topic that only this program reads, and add that one to its topics: `kafka.send(received.forward("billing-again"))?`. Back in `orders`, every other group would get it again.

`consume_batches` gives its block many messages at once, such as for one file with 10,000 of them. `kafka.read("orders")` is a [stream](1-language.md#streams) of all messages of a topic for a question that is asked once, and `kafka.follow("prices")` goes on with the new ones, for a table in memory. Neither needs a group. `received.cloud_event()` reads CloudEvents in both of their forms.

**To see how it goes:** `kafka.client` writes entries that begin with `kafka: ` into the log when a server is away, members come and go, or a message is tried again. `with kafka.measured` counts messages, failures, and what is left to read. `kafka.problems()` has what is wrong now, for an alarm.

A test needs no server. Every topic has three partitions there, and `twice` gives each message a second time, as after a crash:

```ml
import std/async (Async)
import std/encoding (Codec, DecodeError)
import std/net/kafka (Kafka, KafkaError)
import std/observe/log

type Order = { id: i64 } deriving (Codec)

effect Bills { fn add(order: Order) -> Unit }

fn bill_all() -> Unit does Kafka, Async, Bills, Fail[KafkaError], Fail[DecodeError] {
  with received = kafka.consume("billing", ["orders"])?
  Bills.add(received.decode()?)
}

test "an order that comes twice is one bill" {
  let mut bills: Map[i64, Order] = Map.new()
  let (_, sent) = async.simulated {
    with log.ignored
    with kafka.collected(given: [kafka.json("orders", Order { id: 7 })], twice: true)
    handle bill_all()? {
      Bills.add(order) => {
        bills = bills.insert(order.id, order)
        resume(())
      }
    }
  }?
  assert(bills.len() == 1 && sent.is_empty())
}
```

A topic often has more kinds of messages than a program wants. End the type of the messages with `| Other as _`: it takes every kind that the type does not have, so that only broken messages are failures ([Other names](1-language.md#json)).

The servers look like `one.example.com:9093,two.example.com:9093`, with `plaintext://` in front for a server on the same machine without TLS. An `asterion` from `just install` needs `just runtime-kafka "" ~/.cargo/bin` once for programs with Kafka. [`examples/orders_events`](../examples/orders_events) writes events, and [`examples/orders_billing`](../examples/orders_billing) reads them.

## gRPC
Services in all languages call each other with gRPC. `asterion proto` makes a module from each `.proto` file in the folder `proto` of a package. This is a part of `examples/parcels`:

```proto
message Parcel {
  string to = 1;
  int32 weight = 2;
}

service Parcels {
  rpc Send(Parcel) returns (Receipt);
  rpc Track(TrackRequest) returns (stream Step);
}
```

The module has a record for each message and an effect for the service. The caller uses the effect, and `parcels_at` sends it to a server:

<!-- from: examples/parcels/src/main.ast -->
```ml
/// Sends a parcel, and writes each step on its way.
pub fn send(to: String, weight: i32) -> Unit does Parcels, Async, Console, Fail[Status] {
  let receipt = Parcels.send({ ..Parcel.empty(), to: to, weight: weight })?
  print_line("parcel ${receipt.id} costs ${receipt.price} cents")
  for step in Parcels.track({ ..TrackRequest.empty(), id: receipt.id })? {
    let time = step.at.and_then(fn(at) at.to_time()).map(fn(time) "${time}")
    print_line("${time.unwrap_or("some time")} ${step.kind.debug()}")
  }
}
```

The service handles the same effect, and `grpc.serve` runs its handler around each call:

<!-- from: examples/parcels/src/carrier.ast -->
```ml
/// What a parcel does next, a moment after the step before.
fn step(kind: StepKind) -> Step does Clock, Async {
  Async.sleep(Duration.millis(300))
  {
    ..Step.empty(),
    kind: kind,
    at: Some(Timestamp.from_time(Clock.now())),
  }
}

/// Runs `body` with `Parcels` done by the carrier.
pub fn parcels[T, E](body: fn() -> T does (Parcels, E)) -> T does Book, Clock, Async, E {
  with scope = async.scope
  handle body() {
    Parcels.send(parcel) => resume(
      attempt {
        let price = price(parcel)?
        { ..Receipt.empty(), id: Book.add(parcel), price: price }
      },
    )

    Parcels.track(request) => resume(if Book.has(request.id) {
      let kinds = Stream.from_items([StepKind.Taken, StepKind.OnTheWay, StepKind.Delivered])
      grpc.messages(scope, kinds.map(step))
    } else {
      grpc.failed(Status.new(NotFound, "no parcel ${request.id}"))
    })
  }
}
```

- `Parcel.empty()` is a message without anything in it. It is a function of the trait `ProtoMessage`, so a file that uses it has `import std/encoding/proto`. Filling it as in `{ ..Parcel.empty(), to: to }` keeps working when the file gets another field. A message in a field is an `Option`, a `oneof` an `Option` of a sum type, and an `enum` has the variant `Other(number)`.
- A failure is a `Status` with a code such as `NotFound`. If the handler of the service fails in a way of its own, as when a database is away, that ends only the call: with `Unavailable` if the failure goes away again, and otherwise with `Internal`. Whoever called does not see why, and the log has it. In a stream, `.map_err(Status.from_failure)` does the same. A call fails with `DeadlineExceeded` after 30 seconds, or after the time `within` of its `Target.new(url, within: ..)`.
- An operation that gives a stream has no failure of its own: the `?` of the `for` passes on what goes wrong. `grpc.messages` is for a stream that needs more than a call has, here the `Clock`.
- `services |> Service.around(_, fn(next) { .. })` puts code around the answer to each call, and `std/net/grpc/observed` has what belongs there: `with observed.traced`, `with observed.logged`, and `with observed.measured` before `next()`, as for the requests of a web server. For the calls that a program makes, `with observed.calls_logged` in `main` writes a warning for each that failed or was slow, with the address of the service.
- `health.with_health(services)` adds the service with which Kubernetes and others ask whether the server works. [`packages/grpc_extras`](../packages/grpc_extras) has the details of failures that all languages know, and tells tools such as `grpcurl` what a server has.
- When the system asks the server to stop, the calls that run have 10 seconds to end. A panic ends only its call.
- A test runs the code of the caller under the handler of the service, without a server.

`proto.encode` and `proto.decode` are for messages alone, and `proto.encode_json` and `proto.decode_json` have the JSON that other languages expect. A name that the message does not have is a mistake there as well. The types come from a `.proto` file, so the call says otherwise: with `strict: false`, a program reads the answer of a service that is newer than itself.

## Large Bodies, Events, and Web Sockets
A body can go in parts, so that a large file is never in memory at once. That is the effect `HttpStream`. A form with files, for example, needs one line. The server lets as much through as `most_bytes` of `http.serve` says, such as `most_bytes: 67108864` for 64 MiB:

```ml
import std/encoding (Decode)
import std/net/http (HttpStream, Refusal, Request, Response)
import std/net/http/upload (SavedForm)
import std/system/files (FileError, Files)
import std/system/random (Random)

type About = { album: String } deriving (Decode)

fn add(request: Request) -> Response does HttpStream, Files, Random, Fail[Refusal], Fail[FileError] {
  let form: SavedForm[About] = upload.save(request, "photos")?
  http.json(form.files.map(fn(file) "${file.name}: ${file.size}"), status: 201)
}
```

Each file is in the folder then, under a new name that nobody can guess. Its `name` is what the sender called it, and only for showing. There are limits for the number and the size of the files, which `save` has as parameters.

`http.stream_answer` sends an answer in parts, and `request.body_stream()` reads any body in parts. Up to 2 MiB of a body are read before the function begins, and `request.body`, `read_json`, and `read_text` are for those:

```ml
import std/net/http (HttpStream, Refusal, Request, Response)

fn size(request: Request) -> Response does HttpStream, Fail[Refusal] {
  let mut size: usize = 0
  for part in request.body_stream()? { size += part.len() }
  http.text("${size} bytes")
}

fn numbers(_request: Request) -> Response does HttpStream {
  with out = http.stream_answer("text/csv")
  for number in 1..=1000 { out.write_text("${number}\n") }
}
```

An answer can be packed while it goes out, such as a zip file with the rows of a table in it. `zip.create` and `compress.writer` do no more than the writer that they get, so give them one that leaves room for the table:

```ml
import std/core/stream (Writer)
import std/database (Database, DatabaseError, FromRow, sql)
import std/encoding (Encode)
import std/encoding/csv
import std/net/http (HttpStream, Request, Response)
import std/system/zip (ZipError)

type Sale = { item: String, cents: i64 } deriving (Encode, FromRow)

fn export(_request: Request) -> Response
  does (Database, HttpStream, Fail[DatabaseError], Fail[ZipError])
{
  with out = http.stream_answer("application/zip")
  with archive = zip.create(Writer.new(fn(bytes) out.write(bytes)))?
  let sales = database.query_stream(sql"select item, cents from sales").map(fn(sale: Sale) sale)
  archive.add_stream("sales.csv", csv.encode_stream(sales))?
}
```

`std/net/http/events` sends **events**, which a page reads with `EventSource`, and another service with `events.listen`. This sends one each second until the client goes away, which stops the function:

```ml
import std/async (Async)
import std/core/stream (Stream)
import std/net/http (HttpStream, Request, Response)
import std/net/http/events (Event)
import std/time (Duration)

fn ticks(_request: Request) -> Response does Async, HttpStream {
  events.answer(Stream.unfold(0, fn(second) {
    Async.sleep(Duration.seconds(1))
    Some((Event.json(second), second + 1))
  }, fn(_) ()))
}
```

**Nobody misses anything** if each event has a place, and whoever listens says which one they have last. A connection breaks now and then, a copy of the service is replaced, and a browser then comes again by itself, with the `id` of its last event in the header `last-event-id`. A stream of Redis gives each entry such a place, and `streams.follow` gives what is there after it, and then what comes:

```ml
import std/async (Async)
import std/database/redis (Redis, RedisError)
import std/database/redis/streams
import std/net/http (HttpStream, Refusal, Request, Response)
import std/net/http/events (Event)

fn room(request: Request, name: String) -> Response
  does (Redis, HttpStream, Async, Fail[Refusal], Fail[RedisError])
{
  let messages = streams.follow("room:${name}", after: request.header("last-event-id"))
  let heard = messages.map(fn(entry) {
    let text: String = streams.decode(entry)?
    { ..Event.text(text), id: Some(entry.id) }
  })
  events.answer(heard)?
}
```

Each listener has a connection to Redis then. For many thousands of them, one task of each copy listens, with `redis.listen` or `postgres.listen`, and tells the others through a `Publisher`. What is heard this way is only a sign to look, and never the message itself:
- Subscribe first, and then read what is stored after the last place. The other way round, what comes in between is lost.
- Read again from the last place at each sign, and also when `redis.listen` says `Listening`, when `postgres.listen` says `None`, and when the channel of the `Publisher` ends, which it does for a listener that is too slow. Each of them means that signs can be missing.
- A connection can go dead without a word. `redis.listen` notices it after up to 40 seconds and says `Listening` then, so nothing is lost, but it is late. `streams.follow` needs about 10 seconds. If that is too long, look every few seconds as well, also without a sign.
- The places have to appear in their order. The numbers of a column `serial` or `generated always as identity` do not: a transaction that began earlier can end later, so 8 is there before 7, and whoever has 8 never asks for 7. A number that is taken with `update rooms set last = last + 1 where name = ${name} returning last` in the same transaction is right, because the row is locked until its end.
- Whoever listens comes again after every end of the connection, also one that looks right.

With HTTP/1.1, a browser has six connections to a server for all of its tabs, and each tab that listens keeps one. In the sixth tab nothing loads any more. HTTP/2 has no such limit, so let the proxy in front, or the service with [TLS](#tls), speak it.

A page that uses `live` of `std/web/page` does its part by itself. It loads again when its stream opens, and when the versions say that a change did not come.

On a **web socket**, both sides send messages whenever they want. `socket.accept` answers a request with one, and `socket.connect` is the client. Pages of other sites are refused:

```ml
import std/async (Async)
import std/net/http (Http, HttpStream, Refusal, Request, Response)
import std/net/http/socket (SocketError, SocketMessage)
import std/system/random (Random)

fn repeat(request: Request) -> Response does HttpStream, Async, Fail[Refusal] {
  with chat = socket.accept(request)?
  for message in chat.messages()? { chat.send(message)? }
}

fn greet(address: String) -> Option[SocketMessage] does Http, Async, Random, Fail[SocketError] {
  with chat = socket.connect(address)?
  chat.send_text("hello")?
  chat.messages().next()?.map(fn(found) found.0)
}
```

The socket is closed at the end of the block. The loop ends when the other side closes the socket, and fails with `Closed` if the connection broke before that. `accept` leaves such a failure out of the log, so what a server does at the end in any case, such as taking somebody off a list, stands in a `defer`.

`std/encoding/compress` makes bytes smaller (`Gzip`, `Zstd`, and `Brotli`), and `std/system/zip` reads and writes zip files. [`examples/web_server`](../examples/web_server) sends files and events.

## TLS
Most services stand behind a proxy that speaks `https` with the browsers. A server can also do it itself, with the PEM files of its certificate and its key. It looks at the files again while it runs, so a new certificate needs no restart:

```ml
import std/net/http (Tls)
import std/observe/log

fn main() {
  with log.to_standard_error
  let keys = Tls { certificate: "server.pem", key: "server-key.pem" }
  http.serve("0.0.0.0:8443", fn(_) http.text("hello over TLS"), tls: Some(keys))?
}
```

With `clients: Required("roots.pem")`, a server takes only callers with a certificate, and `request.certificate_name()` is the name in it. `Client.new(address, certificate: Some(keys))` shows one, and `roots: Some("roots.pem")` is for a service whose certificate the system does not know. [`examples/https_server`](../examples/https_server) makes certificates for a try.

Whoever records an encrypted connection today may have a quantum computer later. So servers and clients agree on their keys in a way that holds against one (`X25519MLKEM768`), if the other side can do it too, as browsers can. There is nothing to set.

## Connections Without HTTP
`std/net/tcp` carries bytes from one program to another:

```ml
import std/net/tcp (Connection, Tcp, TcpError)
import std/observe/log

fn repeat(connection: Connection) -> Unit does Tcp, Fail[TcpError] {
  while let Some(line) = connection.read_line()? { connection.write_text("${line}\n")? }
}

fn main() {
  with log.to_standard_error
  with address = tcp.served(repeat)?
  with connection = tcp.connect(address)?
  connection.write_text("hello\n")?
  assert(connection.read_line()? == Some("hello"))
}
```

`tcp.serve(address, repeat)` is the same for a program that serves others. It calls the function with each connection in a task of its own, closes the connection after it, and goes on when one fails. `tcp.connect(address, tls: true)` opens an encrypted connection. [`examples/echo_server`](../examples/echo_server) sends back every line that it gets.
