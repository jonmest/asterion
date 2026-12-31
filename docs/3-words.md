# Words

Every technical word we use, sorted by where you meet it.

## In the Language
| Word | Meaning |
|---|---|
| **Type** | What kind of value something is, such as a number or an `Order` |
| **Whole number**, **floating-point number** | The number types of Asterion. Whole numbers are `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, and `usize`; floating-point numbers are `f32` and `f64`, which can have a part after the point |
| **Record** | Several named values together: `{ id: 1, total: 20 }` |
| **Tuple** | Several values together without names: `("tea", 4)` |
| **Sum type**, **variant** | A value that is one of several cases. Each case is a variant: `Open`, `Paid` |
| **GADT** | A sum type whose variants name their own result type. An idea for later |
| **Hidden type** | A type inside a value that the type of the value does not show |
| **Opaque type** | A type whose content only its own file can see. An `Email` can then only be made by the function that checks it |
| **Generic**, **type parameter** | Code that works for many types. In `Option[T]`, `T` stands for any type |
| **Trait** | A list of functions that a type has to offer, such as "can be compared". Called an interface elsewhere |
| **Implementation** | The functions of a trait for one type: `impl Display for Order { ... }` |
| **Bound** | What a type parameter has to offer: the `Display` in `[T: Display]` |
| **Name for several traits** | A short name for traits that are often needed together: `trait Codec = Encode + Decode` |
| **Name for the outside** | What a field or a variant is called in JSON, a database, and everywhere else outside of the program: `"userId"` in `user_id as "userId"` |
| **Tag of a variant** | The field that has the name of the variant where a value is an object outside of the program: `"kind"` in `{"kind": "Paid", "amount": 5}`, for a type with `Codec(tag: "kind")` |
| **Closure** | A function without a name, written where it is needed: `fn(x) x + 1` |
| **Gap** | The `_` in a call such as `f(_, 5)`, which makes a function that waits for this argument |
| **Field by its name** | `.total` with nothing before the dot: the field `total` of a record as a value, which a function can take. Its type is `FieldOf[Order, i32]`, a field of an `Order` with an `i32` in it. `.pool.size` is a **path** |
| **Tag** (of a text) | The name directly before a text, as in `sql"..."` and `path"..."`. It is a function that gets the fixed text and the values one by one, so a value is never taken for a part of the text |
| **Pipeline** | Steps from left to right with `\|>`: `text \|> parse \|> check` is `check(parse(text))` |
| **Range** | Whole numbers in a row: `0..3` is 0, 1, and 2 |
| **Block after a call** | A block written after a call, which passes it as the last argument, as a closure without parameters: `lock.run { ... }` |
| **`with`** (a statement) | A statement that passes the rest of its block to a call, as the block after the call: `with routes.requests`. With names before `=`, the rest is a closure with these parameters: `with scope = async.scope` |
| **Callback** | A function that you give to another function, which then calls it |
| **Module** | One file. `lib.ast` is the module of its folder |
| **Index** (of a folder) | A module that passes on declarations of other modules with `pub import`, so that others do not have to know those. Most are the `lib.ast` of a folder |
| **Part** (of a folder) | A module behind an index. Other packages cannot import it, only what the index passes on |
| **Package** | A folder with the modules of one program or one library |
| **Dependency** | A package that another package uses |
| **Content hash** | A short text that is calculated from the content of files. If one byte changes, the text is different |
| **Lock file** | The file `asterion.lock`, which records exactly which content each dependency has |
| **`allows`** | The system effects that a dependency may use in a program, written in its line in `asterion.toml`. Without it, the package may only calculate |
| **Layer** | A group of modules of a package. `asterion.toml` says which layers a layer may import from |
| **Workspace** | A folder with several packages that share one `asterion.lock` |
| **JSON** | A common text format for data, such as `{"name": "Tea", "count": 2}` |
| **API** | What one program can ask of another, such as what a page can ask of its service. In Asterion it is an effect |
| **Call** | One use of an operation of an API by another program, sent as a request |
| **Read** (an operation that only reads) | An operation that changes nothing, so that sending it again does no harm, as `list`. `reads` of the `api` names it, and it is sent with `GET` |
| **Request ID** | A random text that a page sends with each request in the header `request-id`, which the answer and the log of the service show, so that a problem that a person reports can be found |
| **Time limit** | How long a caller waits for an answer before it stops, as the 30 seconds of a command of a page |
| **Accepted API** | The description of the APIs of a package in its file `api.lock`: what another program sees of them, as `asterion api write` wrote it last. A change that older callers cannot use does not get into it without another version |
| **Older caller**, **newer caller** | A program that was built with an earlier state of an API than the service that it calls, such as a page that stayed open while the service was updated; or with a later one, such as a page that was loaded while a copy of the service was not updated yet |
| **UTC** | The time of the zero line of longitude, without summer time. Times of the library are in UTC |
| **ISO 8601**, **RFC 3339** | Standards for writing a time as text, such as `2026-12-18T19:31:52.004000Z`. RFC 3339 is the smaller one |
| **Prelude** | What every file can use without an import, such as `Option` |
| **Pure** | Only calculates. The same input always gives the same output |
| **In place** | Changed without making a copy, when no other variable or value can see the old one |
| **Effect** | Something that a function needs from outside, such as a store or the clock |
| **`Mutate`** | The effect of a closure that changes a variable outside of it, or sees it change. The compiler finds it, and no program writes it |
| **System effect** | An effect that the system handles when a program runs, such as `Console` |
| **Foreign code** | Code in another language, such as JavaScript, that an `extern` block calls. It can do what the program's effects do not show |
| **Operation** | One function of an effect, such as `Store.load` |
| **Row** | The list of effects in a function's type, after `does`: `does Store, Clock` |
| **Row variable** | "And whatever else": the `E` in `does Store, E` |
| **Handler** | The code that answers the operations of an effect |
| **Answer** | What an operation gives to the code that called it: the value of the clause |
| **Stop** | End a `handle` from one of its clauses, so that the rest of its code does not run |
| **Resume** | Continue the code that was waiting for an answer, to do something after it |
| **Clause** | The part of a handler that answers one operation |
| **Generator** | A JavaScript function that can wait in the middle and go on later |
| **`Fail`** | The effect of functions that can fail. A call of one gives a `Result`, and `?` after it passes the failure on |
| **Panic** | The program ends because of a bug, or, if a request to its server ran into it, that request |
| **Checked function** | A function such as `try_div` or `try_add` that gives `None` where the plain function would stop the program |
| **Slice** | A part of an array from one position up to another, without the upper end, as `items.slice(from, to)` gives |
| **Task** | Code that runs while other code goes on |
| **Scheduler** | The part of the runtime library that decides which task runs next |
| **Scope** | A place where tasks run, which ends only when all of them have ended or been cancelled |
| **Lock** | A value that lets only one task at a time run a piece of code, or as many as it has places. A lock on a *file* does this for several programs |
| **Turn** | The time in which a clause of a handler that tasks share deals with one operation alone, from its start until it ends, calls `resume`, or waits |
| **Cancelled** | Stopped from outside before it ended, so its pending `defer` expressions run and the rest does not |
| **Simulation** | A run of code that waits, in a test, where the clock jumps to the next moment at which something happens: `async.simulated { ... }` |
| **Trying again**, **`CanRetry`** | Doing something once more after it failed. A failure with `CanRetry` says whether that is safe and can help |
| **Repeatable** | Doing it twice does no more than doing it once, such as asking for a page, or a payment with a key by which the other side knows it again |
| **Rate** | How often something may happen in a time, for each key: five tries to sign in, in a quarter of an hour |
| **Channel** | A line of values that tasks send each other. Its *capacity* is how many values can wait in it |
| **Stream**, **writer** | Values that come one after the other, such as the lines of a file, where only one is in memory: a `Stream` of `std/core/stream`. A loop goes through it and closes it. A `Writer` is the other way around: it takes bytes in parts |
| **Publisher**, **subscriber** | A publisher hands each value to every task that asked for it, its subscribers, each through a channel of its own. A subscriber that falls too far behind is dropped |
| **Mode** | A restriction on how a value is used. There is one: `local`, which means "do not keep it" |
| **Kept** | A function argument that is still used after the call, such as what happens on a click |
| **Network** | The connections between programs, also on other computers |
| **Server** | A program that waits for others to ask it something, and answers |
| **Client** | A program that asks a server: the HTTP client sends requests to another program and reads its answers |
| **HTTP** | How browsers and web servers ask and answer. `Http` is the effect that asks, and `HttpServer` the one that answers |
| **URL** | The address of a page or file on the web: `https://example.com/books/1` |
| **Scheme** | The start of a URL before `:`, such as `https`. A URL without one, such as `/books/1`, is relative to the page that uses it |
| **Path**, **segment**, **query** | The parts of a URL after the computer: in `/books/a%20b?id=7`, the path is `/books/a%20b`, its segments are `books` and `a%20b`, and the query is `id=7` |
| **`%` code** | A byte written as `%` and two hex digits in a URL, such as `%20` for a space, so that a character that has a meaning there can be part of a name or value |
| **Punycode** | A way to write a host name with characters outside ASCII as ASCII letters and digits, beginning `xn--`, such as `xn--bcher-kva` for `bücher` |
| **Request** | What a program sends to a server: a kind such as `Get`, a URL, headers, and a body |
| **Response** | What a server sends back: a status, headers, and a body |
| **Status** | The number in a response that says how it went: 200 is fine, 404 is "not found", 500 is "the server failed" |
| **Header** | A name and a value sent with a request or a response: `content-type: text/plain` |
| **Compressed**, **gzip**, **deflate**, **brotli**, **zstd** | A body that is packed smaller before it is sent, and unpacked after it comes. `gzip`, `deflate`, `brotli`, and `zstd` are formats for this; `deflate` is also the compression inside `gzip`. A server names it in the header `content-encoding`, and a client asks for it with `accept-encoding`. `std/encoding/compress` makes and reads all of them |
| **Object storage**, **object**, **bucket** | A server that keeps files, each under a *key* such as `photos/tea.png`, for many programs at once. A file there is an *object*, and a *bucket* is a named collection of them. S3 of AWS was the first one that many people used, and others speak the same protocol. `std/cloud/storage` uses them |
| **CORS** | The rule of browsers that a page can send requests to another server, and read its answers, only if headers of that server allow the address of the page |
| **Zip file** | One file with many files in it, each of them packed smaller, and a list of them at its end. `std/system/zip` reads and writes them |
| **Tar file** | One file with many files in it, one after the other, with their folders, permissions, and links. It has no list and nothing is packed, so it is often in a `gzip` file: `.tar.gz`. `std/system/tar` reads and writes them |
| **CRC-32** | A number of four bytes made of many bytes, which shows that they were changed by accident. It shows nothing about a change on purpose, for which a digest is there |
| **Body** (of a request) | The data that a request or a response carries |
| **In parts** | A body of HTTP that is read or sent a piece at a time, so that it is never in memory at once. A `Stream` reads one, and a `Writer` sends one. Without a length in its head, HTTP/1.1 sends it in *chunks*, each with its own length |
| **TLS**, **`https`** | The encryption of a connection between a client and a server. A URL with `https` asks for HTTP over TLS. The *handshake* at the start agrees on keys, and the server shows its certificate |
| **Certificate**, **root certificate** | A signed statement that a key belongs to a name such as `example.com`, valid for some time. A client accepts it only if a chain of signatures leads to a root certificate that it trusts; the system keeps those in a file such as `/etc/ssl/certs/ca-certificates.crt` |
| **CSV** | A text format for tables in which a line is a row and commas separate its fields. A field can be in quotes, and then it can hold commas, quotes, and line ends |
| **Byte order mark** | The character U+FEFF at the start of a text, which says that it is UTF-8 and is not part of the first value |
| **White space** | The characters that are only a gap: spaces of all kinds, tabs, and line ends. Unicode has a list of them |
| **Scalar value** | The number that Unicode gives a character, such as 97 for `a`. A `Char` is one, and what people see as one character can be several |
| **Regular expression** | A pattern for parts of text, such as `[0-9]+` for a row of digits. `std/text/regex` searches for it in time that grows at most with the pattern and the text |
| **Tag**, **tagged template** | A tag is a name directly before the quotes of a text, such as `regex` in `regex"\d+"`. Together they are a tagged template: the tag is a function that gets the text and the values in it apart from each other |
| **Capture group**, **capture** | A part of a regular expression in parentheses whose match is remembered. A named group has a name before its `?`, such as `(?P<year>[0-9]{4})` |
| **PEM**, **private key** | PEM is the form of text in which certificates and keys are kept in files, between lines such as `-----BEGIN CERTIFICATE-----`. The private key of a certificate is the secret part of its key: whoever has it can show the certificate as their own, so a server keeps it in a file that only it reads |
| **HTTP/2**, **ALPN** | A newer form of HTTP that sends many requests over one connection at once, with the same methods, headers, and bodies. Over TLS, client and server pick HTTP/2 or HTTP/1.1 during the handshake, which is called ALPN |
| **Hash** of a key | A number that is calculated from a key and is the same for equal keys. A map finds an entry by it without comparing the key with many others. No program sees it |
| **Hash of a password**, **salt**, **Argon2id**, **PBKDF2** | What a service keeps instead of a password: a text made from it by a function that is slow on purpose, and that nobody can turn back. Argon2id also needs much memory for each try; PBKDF2 is older and needs none. The *salt* is random bytes that go into it, so that two people with the same password have different hashes |
| **Postgres**, **SQL** | A database server that many services use, and the language in which it is asked. `std/database/postgres` is its client |
| **Redis**, **Valkey** | Two servers that keep values in memory for all programs of a system, each value under a key and with an end if it needs one. They speak the same language. `std/database/redis` is the client |
| **Cluster**, **Sentinel** (of Redis) | Two ways to run several servers of Redis. In a *cluster*, each server has a part of the keys. A *Sentinel* is a program that watches a server and its copies, and says which of them takes writes now |
| **Set aside** | To put work that cannot be done where it stops nobody and nobody loses it, such as an entry of a stream into a second stream. Others call such a place a dead letter queue |
| **SQLite** | A database in SQL that is a file and a part of the program instead of a server. `std/database/sqlite` has it |
| **Parameter** (of a statement) | A value that goes to a database apart from the text of the statement, so that it cannot change what the statement does. The text has `$1` in its place |
| **Transaction** | Several changes of a database that are kept together or not at all. A *savepoint* is a point inside one to which it can go back |
| **Migration** | A change of the tables of a database, applied once and remembered there |
| **DynamoDB**, **AWS** | The database that Amazon runs for others, and the name of all its services. DynamoDB has no SQL: a program sends JSON over HTTPS. The package `dynamodb` is its client |
| **Item**, **attribute** | What a table of DynamoDB has in place of rows and columns. An *item* is a set of names with values, its *attributes*, and each item can have other ones |
| **Partition key**, **sort key**, **index** | The one or two attributes that name an item of DynamoDB. A query reads the items with one partition key in the order of their sort keys. An *index* is the same table with another key |
| **Placeholder** | A short name such as `:v0` in the text of a request, which says where a value belongs that is sent next to the text |
| **Digest**, **SHA-256**, **HMAC** | A *digest* is a few bytes made of many, so that any change of the many changes it, and nobody can find other bytes with the same one. SHA-256 makes one of 32 bytes. HMAC makes one with a secret key, which shows that the sender knows the key. `std/crypto` has both |
| **Time zone**, **offset** | The places whose clocks show the same time, and how far these clocks are ahead of UTC at a moment. In most of Europe the *offset* is one hour in winter and two in summer |
| **IANA**, **TZif** | The organization that keeps the list of all time zones, their names, such as `Europe/Stockholm`, and every change of their clocks. *TZif* is the form of a file with the changes of one zone |
| **Log**, **entry**, **field** | What a program writes about its work. An *entry* has a level, which says how much it matters, a message, and *fields*, which are names with values. `std/observe/log` writes them |
| **Option**, **positional argument**, **command** (of a program) | What a person writes after the name of a program. An *option* has a name, as in `--port 80`, a *positional argument* has only its place, as the files of `cat a.txt b.txt`, and a *command* says what to do, as `add` in `notes add`. `std/system/args` reads them |
| **Process**, **signal**, **session** | A *process* is a program that runs. A *signal* is a short message of the system to one, such as that of Ctrl-C: `SIGTERM` asks it to end, and `SIGKILL` ends it at once. `kill` sends one. A *session* is a process with those that it started and that did not leave it, so that a signal can reach all of them |
| **Shell** | A program such as `sh` that reads commands as text, in which characters such as `*`, `;`, and `$` mean something. `std/system/processes` runs programs without one |
| **Pipe** (of programs) | What `|` is in a shell: the output of one program is the input of the next one while both run |
| **Completion** (in a shell) | What the Tab key offers for the rest of a word: options, commands, and files |
| **Exit code** | The number with which a program ends. 0 means that all went well |
| **Environment variable** | A name with a text that a program gets from whoever starts it, such as `SHOP_ADDRESS` |
| **systemd** | The part of most Linux systems that starts services with the machine, and again after they ended |
| **Proxy** | A server that takes requests and passes them on to another one, often because it speaks TLS for it |
| **Link**, **permissions** (of a file), **umask** | A *link* is an entry in a folder that points to a file or folder somewhere else. A *hard link* is a second path of the same file. The *permissions* say who may read, write, and run a file: `0o600` is only its user. The *umask* is a setting of each process that says which permissions its new files do not get: with `0o022`, others can read them and not write them |
| **Pattern** (of a path) | Text with signs that stand for others, such as `src/**/*.md`: `*` for any characters of a name, `**` for any folders |
| **Named pipe**, **socket**, **device** | Things in a folder that are no files: two programs talk through a *named pipe*, a program answers others at a *socket*, and a *device* is a part of the machine, such as a disk |
| **Watch** (a folder) | To wait for changes in it, as `files.watch` does |
| **Packed file** | A file whose content is put into the program when it is built (`std/system/embed`) |
| **Standard error** | The second output of a program, for what is about its work and not its result. A terminal shows both |
| **Prometheus**, **label** | A server that reads the measurements of services from a page of theirs every few seconds and keeps them. A *label* is a name with a value that tells the numbers of one measurement apart, such as `status="404"` |
| **Counter**, **gauge**, **histogram** | A number that only grows, a number that goes up and down, and how often values were in each of several ranges |
| **Trace**, **span**, **`traceparent`** | A *span* is a named piece of work with its start and its end, and a *trace* is all spans that belong to one request, also those of other services. The header `traceparent` names both on the way from one service to the next |
| **Profile**, **sample**, **pprof** | A *profile* says where a program uses the processor or the memory. It is made of *samples*: looking a hundred times in a second is enough to see where most of the time goes. pprof is the format of a file for it, and the name of the tool of Go that shows it; speedscope shows it in a browser |
| **OpenTelemetry**, **collector**, **OTLP** | A standard for traces and measurements, the program that takes them from services, and the form in which they are sent to it. Jaeger is a program that takes and shows traces |
| **Checksum** | A digest of a file, written beside it, that shows whether the file came as it was made |
| **Attestation** | A statement signed by GitHub that says which commit and which workflow a file was made from. `gh attestation verify <file> --repo jonmest/asterion` checks it |
| **Sealing**, **AES-256-GCM**, **nonce** | *Sealing* hides bytes with a key, and protects them and other bytes next to them from changes, which others call AEAD. *AES-256-GCM* does it with a key of 32 bytes. A *nonce* is a few bytes that are another ones each time a key is used, and no secret; the library makes them |
| **Public key**, **signature** | Keys that come in pairs: the *private* half stays secret, and everyone can have the *public* half. A *signature* is made with the private half and checked with the public one, so it shows who wrote something. Ed25519, ECDSA, and RSA do it |
| **Agreeing on a secret**, **HKDF** | Two sides that send each other only their public keys get the same secret, which nobody else can find. X25519 and ECDH do it, as in TLS. *HKDF* makes keys of a secret, another one for each purpose |
| **Quantum computer**, **ML-KEM**, **X25519MLKEM768** | A *quantum computer* that is large enough could find the secret of X25519 and ECDH from what was sent, also from a connection that was recorded years before. Nobody has one yet. *ML-KEM* agrees on a secret in a way for which no such method is known: one side sends a public key, and the other one hides a secret with it. *X25519MLKEM768* is both together, so that both have to be broken |
| **Token**, **JWT**, **claim**, **issuer**, **audience** | A short text that says who someone is and until when, with a signature. JSON Web Tokens (JWT) are the usual form. A *claim* is one thing that it says. The *issuer* is who made it, and the *audience* the service that it is for. A *JSON Web Key Set* has the public keys of an issuer, so that others can check its tokens |
| **OAuth**, **OpenID Connect**, **provider**, **scope** | OAuth 2 lets a program use a service in the name of a person without their password: a *provider*, which has the account, gives it a token. A *scope* is one thing that the token is good for, such as `orders:read`. OpenID Connect adds an *ID token*, which says who the person is, so that they can sign in with this account elsewhere. `std/web/oauth` has both |
| **PKCE**, **state**, **nonce** of a sign-in | Three secrets for one use that tie an answer of a provider to the browser that asked. PKCE shows the provider that the same program asks for the token, `state` shows the program that the answer belongs to this browser, and the nonce that the ID token was made for this sign-in |
| **Session** | What a service knows of a browser between two requests, above all who is signed in. `std/web/sessions` keeps it in a cookie or in a store |
| **DER**, **PKCS#8** | DER is the form in bytes that keys and certificates have inside of PEM. PKCS#8 says how a private key is written in it |
| **Pool** | Connections that are kept open and used again |
| **Pooler** | A program between others and a database that shares its few connections between them, such as PgBouncer. Two statements of one program can go through two connections of the server |
| **Standby**, **failover** | A copy of a database that follows it and can only be read, and the moment when it takes the place of the first one |
| **Channel binding** | A login that is bound to the certificate of the server, so that nobody in the middle can pass it on |
| **`libpq`** | The client of Postgres in C, by its own authors. Most others read the same addresses |
| **Kafka**, **topic**, **partition** | Servers that keep messages in *topics*, so that programs can read them later, more than once, and each at its own pace. A topic is divided into *partitions*, and messages stay in order only within one. `std/net/kafka` is its client |
| **Group**, **member** (of Kafka) | Programs that share out the messages of topics: each partition belongs to one *member* of the group, and the servers keep how far the group is done with it |
| **Replica** (of Kafka) | A copy of a partition on another server. One is *in step* if it has everything that was sent so far |
| **Lag** (of Kafka) | How many messages of a partition a group is not done with yet |
| **Set aside** (of Kafka) | A message that cannot be handled goes to another topic with the reason, so that the others go on. Others call this a dead letter queue |
| **CloudEvent** | An event in a form that many services agree on: who says it (`source`), what happened (`type`), its number (`id`), and the data. In Kafka, all of it is in the value, or its attributes are headers |
| **Schema registry** | A server that keeps the forms of messages. Programs that use one put the number of the form in front of each message |
| **Protocol Buffers**, **`.proto` file**, **message** | A way to write data as few bytes that programs in all languages read. A *`.proto` file* says which fields each *message* has, each with a number that stands for its name in the bytes. `asterion proto` makes records from it |
| **gRPC** | Calls between programs in any language, with messages of Protocol Buffers over HTTP/2. A `.proto` file names the calls of a service, and `asterion proto` makes an effect of them |
| **Metadata**, **trailers** | What goes with a call of gRPC besides its messages, as names and values. *Trailers* are those at the end, where the server says how the call went |
| **Stub** (of gRPC) | The code that makes a call to another program look like a call of a function, which `asterion proto` writes with `std/net/grpc/stubs` |
| **Reflection** (of gRPC) | A service that tells tools which other services a server has, and what their messages are |
| **SASL**, **SCRAM** | The ways in which a program says who it is to a server such as Kafka. With SCRAM, the server never gets the password itself |
| **LLVM libc** | The C library of LLVM. A native program has its functions that copy, fill, and compare memory, and everything else of musl |
| **rustls**, **ring**, **mlkem-native** | A Rust library for TLS, the library of cryptography in Rust, C, and assembly under it, and the code in C that adds ML-KEM |
| **Values over time**, **feed**, **event** | The result of an operation that gives one value after another as they happen, such as the changes of a list, as a `Feed[T]` of `std/net/remote`. On the way, each value is an *event*: a line `data:` with its JSON, in a body of the type `text/event-stream` that stays open |
| **Heartbeat** | A line without a value that a service sends on a quiet stream, so that nothing on the way closes the connection, and so that it finds out when the other side is gone |
| **Subscription** | A stream that a page keeps open while a component wants the data that follows it, or a channel that a `Publisher` gives each reader |
| **Flow** | The code of one event of a page, from the click to its last change, as one piece of code that waits for its calls. The code of a button of `std/web/page` runs as one |
| **Component** | A part of a page that keeps its own state, loads its own data, and says what happens when people use it, as a function with the effect `View` of `std/web/page`. `examples/notes_components` is a page of them |
| **State** (of a component) | A value that a component keeps from one draw to the next, as a `State` that `state` gives: read with `get`, changed with `set` or `update` |
| **Draw** | One run of the components of a page, which says what is on it. A draw only reads; it changes nothing |
| **App** | A workspace whose `asterion.toml` has `[app]`: a page and the service that it talks to, which `asterion dev` and `asterion build` put together |
| **Session** (of a page) | Everything that the components of a page keep, as one value: their states, the data that came, and the history. All code of the page shares it |
| **Load**, **live data** | Data that a component asks a service for while it is drawn, as `load` and `live` of `std/web/page`, loaded again when its request changes. Live data also follows a stream of changes |
| **Route** (of a server) | Which requests a function answers, as a value: `Route.get("/orders/:id", find)`. An array of routes is a server |
| **Path**, **step** (of a path) | The part of an address after the server, and what is between two `/` of it: `/orders/7` has the steps `orders` and `7`. `path"/orders/${id}"` writes one, and reads one in a pattern |
| **Around** (of routes) | What a server does for several routes in the same way, such as writing a log or finding out who asks. Called middleware elsewhere |
| **Refusal** | An answer that says why a request does not get what it asked for, with a status such as 404, as a failure of the function of a route |
| **Multipart** | How a browser sends a form with files: each field is a part with a few headers and its content |
| **Web socket** | A connection between a page or a program and a server on which both sides send messages whenever they want |
| **Route** (of a page), **link** | An address of an app and the page that it shows, as a value: `route("/", notes_page)`. A link goes to another address of the app without loading the page again |
| **Version** (of a value that a page keeps live) | The number of changes that a service had made when it made a value, as a `Versioned[T]` of `std/net/remote`. A page compares versions to put a value that it loaded and the changes of a stream in the right order; a value that is older than what the page shows is *stale* |
| **Address**, **port** | Where a server listens: a computer and a port, as in `127.0.0.1:8080`. The port is the number that tells the servers on one computer apart |
| **Connection** | A line between two programs, on which both can send bytes. `std/net/tcp` makes them |
| **Encrypt** | Change data so that only the other side can read it. HTTPS is HTTP that does this |
| **HTML** | The text that a browser reads to show a page: `<p class="note">Tea</p>` |
| **Element**, **attribute** | A part of a page, such as `p`, with what it holds inside; an attribute is a name and a value in its start tag, such as `class="note"` |
| **Focus** | The one field or button of a page that gets what people type |
| **Key** (of a list) | A text that says which item an element of a list shows, so that the page keeps the right element when the list changes |
| **First page**, **take over** | The page as a server sends it, with the HTML of its view and its data already in it, so that people see it before its script runs. The script then *takes over* the elements that are there instead of making them again, as `std/web/page/server` and `browser.run` do. Elsewhere called server-side rendering and hydration |
| **Cache** | A copy that is kept to give it again without asking: values in the memory of a program (`std/async/cache`), or an answer that a browser or a server on the way keeps. `cache-control: no-store` says to keep none |
| **Draft** | What people typed into a form for a record, with the reasons why its fields are refused, as `draft` of `std/web/page` keeps it |
| **Renderer** | In React, the part that turns components into something: the page, HTML text, or a value for a test |
| **Immediate mode** | A way to build a user interface in which the program calls one function per element each time it draws, and keeps no tree of its own |
| **Tagless final** | A program written against an interface, which runs with several implementations of it |

## In the Compiler
| Word | Meaning |
|---|---|
| **Token** | The smallest piece of code: a word, a number, or a sign |
| **Lexer** | Cuts text into tokens |
| **Parser** | Turns tokens into a tree |
| **Grammar** | The rules for what may stand where |
| **Syntax tree** | Code as a tree that shows what belongs together. With all spaces and comments, it is called *lossless* |
| **Crate** | A library in Rust |
| **Lifetime** | A name in Rust, such as `'program`, that says what a borrowed value belongs to and how long it can be used |
| **Item** | A declaration at the top of a file: a function, type, or test |
| **Signature** | The outside of a function: its parameters, result, and effects |
| **Body** | The inside of a function |
| **Resolve** | Find out what a name means |
| **Scope** (of names) | The names that can be used at some place |
| **Lowering** | Turning code into a simpler form for the next step |
| **Inference** | Finding out types that nobody wrote down |
| **Unify** | Make two types equal, and thereby answer open questions: if `Option[?]` has to equal `Option[i32]`, then `?` is `i32` |
| **Exhaustive** | A `match` that covers every case |
| **Diagnostic** | An error or a warning |
| **Arena** | A list that holds all parts of a tree |
| **Leaf**, **branch** (of a map) | The parts of the tree in which a map keeps its entries. A leaf has up to 32 keys and their values, and a branch up to 32 leaves or other branches |
| **Interning** | Storing every name once, and using its number from then on |
| **Target** | What a program is turned into: machine code, which `asterion.toml` calls `native`, or JavaScript for the `browser` |
| **Core** | A smaller form of Asterion that a program is turned into after all checks. Every target starts from it |
| **Stop signal** | The second word that a function of machine code gives back, after its value: zero for a normal result, or the mark of what stopped its code, such as a failure, a handler, or a panic inside `catch_panic` or a request |
| **`Dup`, `Drop`** | The two steps of a reference count in MIR: `Dup` says that one more owner holds a value, and `Drop` says that one owner lets go of it |
| **Runtime** | The JavaScript that the compiler adds to a program, such as the checks of arithmetic and the handlers of system effects. A program gets only the parts of it that it uses. On machine code, the **runtime library**: Rust code built once by us for each kind of machine and joined to every program |
| **Evidence** | How a type implements a trait. A function with a bound gets it from its caller |
| **Node** | A program that runs JavaScript outside of a browser. The tests of pages run with it |
| **Promise** | A JavaScript value for a result that comes later, such as the answer of `fetch` |
| **Language server** | A program that an editor starts and asks about the code: its errors, the type at a place, where a name is declared. `asterion lsp` is the one for Asterion |
| **Debugger**, **gdb**, **lldb** | A program that runs another one, stops it where a person wants, and shows its calls and variables. gdb and lldb are the two that Linux systems have |
| **Breakpoint** | A place in the code at which a debugger stops the program |
| **Step** | Going on in a debugger until the next line of the code |
| **Debug Adapter Protocol** | How an editor and a debugger talk with each other, as the Language Server Protocol is for language servers |
| **Language Server Protocol**, **LSP** | How editors and language servers speak with each other, so that one server works in every editor |
| **Completion** | What an editor offers to write at the place of the cursor while code is typed, such as the fields and functions after `value.`. The language server finds them |
| **Signature help** | What an editor shows inside the parentheses of a call: the declaration of the function, with the parameter at the cursor marked |
| **JSON-RPC** | Messages in JSON that ask a program to do something and carry its answer. The Language Server Protocol is built on it |
| **Hover** | What an editor shows when the mouse or cursor rests on a name: for Asterion, its type and its doc comment |
| **Code action**, **quick fix** | Something an editor offers to change code with one command, such as adding an import that is missing. The language server offers these for most messages |
| **Reference** (of a name) | A use of a name in the code. The language server finds every use of a name in all packages of the workspace |
| **Highlight** (in a document) | The uses of a name in the file that is open, which an editor marks |
| **Inlay hint** | Text that an editor shows beside code that was not written there, such as the inferred type of a `let`, the effects of a function, or what a `with` handles |
| **Folding range** | Lines of a file that an editor can hide together, such as a block, a match, a declaration, a comment of several lines, or a group of imports |
| **Workspace symbol** | A name declared in a file of the project that an editor finds by a part of the name |
| **Semantic token** | A word of a file with the kind that its meaning gives it, such as a type, a function, or a variable, so that an editor can color it |
| **UTF-8**, **UTF-16** | Two ways to store text as numbers. A place in a line counts bytes of UTF-8 in the compiler, and units of UTF-16 in most editors, so the language server converts them |
| **Code generator** | The part of a compiler that writes machine code |
| **Cranelift** | A code generator written in Rust, which wasmtime uses. It is fast, and optimises less than LLVM |
| **LLVM** | The code generator of Rust, Swift, and `clang`. It optimises more than Cranelift, and is slower and much larger |
| **MIR** | The form of a program after Core in which every value has a name and the order of steps is fixed. The native target turns Core into it, and Cranelift turns it into machine code |
| **Local** | A named place in a function of MIR that holds one value |
| **Object file** | Machine code of one part of a program, which is not a program yet |
| **Linker** | The program that joins object files and libraries into one program. **libwild**, **`mold`**, and **`ld.lld`** are linkers; libwild is written in Rust and can run inside another program |
| **Static program** | A program in one file that needs nothing else from the machine where it runs, not even its C library |
| **musl** | A small C library that can be put into a static program. Most Linux systems use another one, glibc |
| **Container**, **image** | A program packed with the files it needs, so that it runs the same on every server. An image built from **`scratch`** holds nothing but the program; a **distroless** image holds only a few files that programs often need |
| **Layer** (of an image) | One of the packed folders that an image is made of, which are laid over each other. A server that has a layer already does not load it again |
| **Registry**, **digest** | A server that keeps images and gives them to other servers. It knows each one by its digest, the SHA-256 of its description |
| **Root certificates** | The list of those whose signature makes the certificate of a server valid. A system has one, and a program needs it to use TLS |
| **Program image** | The code, data, and list of runtime functions of a native program, put after the start program in one executable. The runtime library maps it into memory and runs it |
| **Start program** | `asterion-start`, the part of the runtime library that starts a native program. The image of the program is appended to a copy of it, and it finds the image through a trailer at the end of the file. `asterion-start-plain` is the same without TLS, HTTP/2, the client of Postgres, gRPC, and compression, for a program that needs none of them, and `asterion-start-kafka` also has the client of Kafka. There is one of each for every kind of machine that native programs are built for |
| **Case**, **seed** (of a test) | A *case* is one run of the block of `every_case` or `random_cases` of `std/testing`, with values that it chose. The cases of `random_cases` follow from a number, the *seed*, so the same seed gives the same cases |
| **Test runner** | The part of the start program that runs each test of a native program in a child process |
| **Trailer** | A short record at the end of a native executable that says where the program image starts and how long it is |
| **ELF** | The form of the files with programs on Linux. Its header says which parts of the file go where in the memory |
| **DWARF** | The form in which a program says for debuggers which code belongs to which line, and where its variables are |
| **Frame** | The part of the stack that belongs to one call: its variables, and where the call goes on when it ends |
| **Fixup** | A place in the program image that the start program fills with an address when it loads the program |
| **Image base** | The address in memory where the start program maps the program image; each fixup gets this address added |
| **Runtime function table**, **entry** (of a function) | The list of functions that the runtime library offers to compiled code, in a fixed order. The start program fills the table with the addresses of their entries when it loads the image. The *entry* of such a function is a few instructions that note where the program called it, and then go on with the function |
| **Static object** | A value that a native program has once, before it runs, such as a text or a function used as a value. It is stored in the program image |
| **Kind of machine** | The processor and the operating system that a program is built for, such as arm64 Linux |
| **Processor core** | One part of a processor that runs code. A server has several, and several threads run at the same time |
| **x86-64-v3** | A level of processors for PCs and servers: what those of Intel have since 2013 and those of AMD since 2015, except for some cheap ones. Native programs for x86-64 need it |
| **Processor time** | The time that the processor spends running a program, not the time it waits. `/usr/bin/time` reports it as the time of the program and of the system |
| **Thread** | A line of work that the operating system runs. Threads of one program share its memory |
| **Stack** | The memory where a running function keeps its variables. Each call adds to it, and a stack that is full ends the program |
| **Stack of its own**, **fiber** | A stack for one task, so that the task can stop in the middle of any function and go on later, also on another thread |
| **State machine** | A function turned into an object that keeps its variables between waits, so that it can stop and go on without a stack of its own. Rust's `async` functions and JavaScript's generators are state machines |
| **Future** | A Rust value for a result that comes later, which Tokio waits for |
| **`libc`** | The C library of the system and the Rust crate that names its functions, such as `write`, `malloc`, and `sigwait`. The runtime library uses it |
| **corosensei** | The Rust library that runs code on a stack of its own, used for fibers |
| **Tokio** | The Rust library that most Rust services use to wait for many things at once on all processor cores |
| **V8**, **QuickJS**, **Boa** | Programs that run JavaScript. V8 is the one of Chrome and Node |
| **WebAssembly**, **wasmtime** | A form of machine code that runs inside another program, and a Rust program that runs it |
| **Reference count** | A number in each value that says how many places hold it. When it reaches 0, the memory is freed |
| **Shared value** | A value that more than one task can reach, so its reference count changes in atomic steps. In a native program, the runtime marks such a value as shared when a task hands it to another task |
| **Atomic** | Changed in one step that no other thread can see half done. Slower than an ordinary change |
| **Collector** | A part of a runtime that finds memory that nothing reaches any more and frees it. Boehm's collector and MMTk are two |
| **Stack map** | What a code generator tells a collector: where on the stack each address of a value is |
| **Allocator** | The code that hands out memory and takes it back. mimalloc is a fast one |
| **Inline** | Write the code of a small operation or function at the place where it is used, instead of a call |
| **Specialise** | Make a copy of generic code for one type, which can be faster than the shared version |
| **Sanitizer**, **valgrind**, **Miri** | Tools that run a program and report memory that is used after it was freed, or never freed |
| **Differential testing** | Running the same programs, often made at random, on two targets and comparing what they print |
| **Runtime library** | The Rust code in every native program that the compiler does not write: objects and their counts, text, tasks, files, and the network. It is built once as `asterion-start` and shipped with `asterion` |
| **Cargo workspace** | Rust crates that are built together, with one `Cargo.lock` and shared settings. The compiler is one, and the runtime library another, because it is built for musl |
| **Manifest** | The file `Cargo.toml` of a crate or of a Cargo workspace |
| **Build profile** | The settings with which Cargo builds, such as how much it optimises: one for `cargo build --release`, another for tests |
| **LTO** | Link-time optimisation: all crates of a program are optimised together at the end, so that a small function of one crate can be inlined into another |
| **Layer** (of crates) | A place in the order of crates. A crate may only use crates of lower layers, which `compiler/layers.toml` lists |
| **Cycle** (of crates or files) | Parts that use each other, directly or through others, so that none of them can be understood or built first |
| **Main file** (of a folder) | The file `name.rs` next to the folder `name/`, or `lib.rs`, which only lists the files of the folder with `mod` and `use` |
| **Unit test** | A test inside the file of the code that it tests, which can reach the private functions of that file |
| **Macro** | Rust code that writes code, such as the list of the functions of the runtime library that `asterion-abi` gives to both sides |
| **Function pointer** | The address of a function, kept in a variable, so that code can call a function that it does not know by name |
| **Upward call** | A call from a lower crate into a higher one, through a function pointer that the higher one installs at the start, so that the lower crate does not depend on it |
| **`unsafe`** | Rust code that the Rust compiler cannot prove safe, such as reading memory at an address. The runtime library needs it; the compiler forbids it |
| **`extern "C"`** | A Rust function that is called the way C calls functions, so that machine code from Cranelift can call it |
| **Signal handler** | A function that the operating system calls when something goes wrong in a program, such as a read beyond the end of a stack |
| **Guard area** | Memory at the end of a stack that may not be read or written, so that a stack that is full is noticed instead of overwriting other memory |
| **Standard output**, **standard input** | Where a program prints text, and where it reads text that comes from outside. A panic writes standard output out before it ends the program |
| **File descriptor** | The number by which a program refers to an open file, a connection, or its standard output |
| **Reactor** | The threads of Tokio that wait for input and output, such as files and connections, while the tasks that asked do other work or wait |
| **hyper** | The Rust library for HTTP that the runtime library uses for servers and the client |
| **http-body-util** | The Rust library for the body of an HTTP request or response, used with hyper |

## In the Project
| Word | Meaning |
|---|---|
| **Spec** | The exact rules of the language, in `design/spec/` |
| **Lint** | A check for suspicious or forbidden code. Clippy is the one for Rust |
| **Coverage** | Which lines of a program its tests reach. `asterion test --coverage` shows it |
| **lcov** | A format of text for coverage that editors and other tools read |
| **Snapshot** | A file with the expected output of a test. If the output changes, the test fails until someone accepts the new one |
| **Random test**, **property test** | A test that makes up its own input, thousands of times |
| **Ratchet** | A number that may only get better, such as how many rules have no test |
| **Lean** | A tool for proofs that a computer checks. We use it for the riskiest rules. It is also a programming language whose reference counts are plain while one thread holds a value and atomic once it is shared |
