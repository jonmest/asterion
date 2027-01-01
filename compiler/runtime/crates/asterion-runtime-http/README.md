# `asterion-runtime-http`

Web servers and the client of the runtime library of the native target, on hyper and the threads
of the reactor (decisions 0029 and 0030). Servers speak HTTP/1.1, and over TLS HTTP/2 or HTTP/1.1 as
the client chooses during the handshake. The client speaks
HTTP/1.1, and for `https` TLS, with HTTP/2 when the server chooses it during the handshake. It uses
`asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`,
`asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-io`,
`asterion-runtime-compress`, `http-body-util`,
`hyper`, `libc` (for the numbers of the errors of the system in `problems.rs`, and the limit of open
files), `rustls` with `ring`, `tokio`, and `tokio-rustls`. With the feature
`compression` it also decodes brotli and zstd (decision 0035).

## What is in it

- **`server.rs` and `server/`.** Web servers (PRG-18): listening, taking requests in order, and
  stopping (`servers.rs`); a request that arrives, with its body whole or kept to be read in parts
  (`arrived.rs`); the answers, whole or a status and headers whose body follows in parts
  (`answers.rs`), and what a request has until then, its body among it (`Asked`); the request that a task of a server answers, which the tasks that it starts know
  too (`requests.rs`); and a client that goes away before its answer is whole, which cancels the
  task of its request function so that its `defer` expressions run (`gone.rs`).
  - Servers with keys read them before they listen, look at their files again at most once a
    second when a connection arrives, and speak TLS on each connection, with HTTP/2 or HTTP/1.1 on top (`secure.rs`). A handshake may take 10 seconds.
    Files whose metadata did not change are not read again, and TLS 1.3 sessions are resumed with tickets until the keys change.
    Files that are not whole, or that changed less than a second ago, are not taken (`keys.rs`).
    HTTP/2 gives a request its host in the URL; the server gives the program the path and a
    header `host`, as over HTTP/1.1 (`arrived.rs`).
  - A server that asks its clients for certificates lets rustls check them against its roots, and
    gives the program the common name (`names.rs`). `keys.rs` reads certificates and keys for
    servers and for the client. If a handshake fails, the server reads what the client still sends
    for up to a second, so that the client gets the alert that says why.
  - A server has as many connections open as its settings say, 10000 if they say nothing, and leaves
    the others in the system (`servers.rs`). It lets the program have as many files open as the
    system allows (`open_files.rs`). A connection of HTTP/2 is closed when no request was open for
    as long as the settings say, as hyper does for HTTP/1.1, and carries at most 100 requests at once
    (`idle.rs`). It ends when all of them wait for a client that takes nothing (`untaken.rs`).
    A request whose client sends nothing of the body for 10 seconds, while the server or the
    program waits for it, is cut off (`arrived.rs`, `streams.rs`).
- **The features `tls` and `compression`.** TLS and HTTP/2, for the client and for servers, which
  the start program without them leaves out (`client/without_tls.rs`, `server/without_tls.rs`),
  and brotli and zstd for answers of the client (decision 0035). `executor.rs` runs the work of
  HTTP/2 on the threads of the reactor.
- **`client.rs` and `client/`.** Requests to web servers, whose answers are read in parts
  (PRG-16, PRG-19): where a URL goes (`target.rs`); the requests (`requests.rs`); connections over
  TCP, TLS for `https` (`tls.rs`), and HTTP/1.1 or HTTP/2 on top (`connections.rs`); the connections that
  are kept between requests (`pool.rs`); and answers that point elsewhere, which are followed as
  `fetch` follows them, unless the request is only for its address (`redirects.rs`).
  - The client offers HTTP/2 and HTTP/1.1 during the TLS handshake (ALPN), as `fetch` of Node
    does; over plain TCP it speaks HTTP/1.1. It asks for `gzip` and `deflate` encodings and
    decodes `gzip`, `deflate`, `br`, and `zstd`, also when they are stacked, as the parts of a
    body arrive (`decoding.rs`).
  - The body of an answer that points elsewhere is read in the background so that its connection
    can be used again, for at most the time of the request or one second, whichever is shorter. A
    body that does not end in that time closes its connection.
  - Connections are kept for each scheme, host, and port, for at most 50 seconds, or for as long as the server
    said (`pool.rs`): at most 32, and those of HTTP/2 are shared by requests, which wait for one that is just made
    (`connections/making.rs`). `connections/together.rs` counts the
    requests on one: it takes as many as the server allows, and none any more when nothing comes on it. A request that a kept
    connection did not send, or a `GET`, `HEAD`, `OPTIONS`, `PUT`, or `DELETE` with a whole body
    whose kept connection was closed by the server, goes once more on a new connection. The
    start program closes the kept connections when `main` ends.
  - A request can present a certificate (`tls.rs`). Its files are looked at for each request, and
    read again only when their metadata changed; a kept connection is only used for requests with
    the same certificate.
  - With TLS 1.3 a server refuses the certificate of the client after the client is done with the
    handshake. `refusals.rs` keeps what the server said, also when the connection ends before it
    took the request, so that the request fails with the reason.
  - The certificate of the server and its name are always checked, against the root certificates
    of the system: the file that `SSL_CERT_FILE` names or the folders of `SSL_CERT_DIR`, as
    OpenSSL and curl read them, or else the usual places of Linux, such as
    `/etc/ssl/certs/ca-certificates.crt`. None are compiled in, so an image from `scratch` needs
    that file copied in, or `https` fails with `NoAnswer`.
- **`streams.rs` and `writers.rs`.** Bodies that the program reads in parts, and bodies in parts
  that it writes. A part waits until the other side took the one before.
- **`outgoing.rs`.** The bodies that a server or the client sends.
- **`shapes.rs`.** The values of `std/net/http` that the runtime library reads and makes.
- **`problems.rs`.** What went wrong with a request or a server, as `HttpProblem` says, with the
  messages of Node.
- **`io.rs`.** Connections of Tokio, over TCP or TLS, as hyper reads and writes them.
- **`timer.rs`.** The clock of Tokio for hyper, which needs one for the time limits of a
  connection.
- **`kept.rs`.** The bytes that a reader of a stream gave back (PRG-24), kept by the number of the
  stream outside of the objects of the program.

## What callers rely on

- Servers, streams, requests, and writers are in the objects of the program, by `handles` of `asterion-runtime-io`, so
  that one that was closed is always noticed. `unused` closes one whose last reference goes. A request without a body has
  none that is kept.
- The work runs on the threads of the reactor of `asterion-runtime-io`; a task that waits for it is
  put aside, so other tasks run.

## `unsafe`

Two blocks in `io.rs`, which let Tokio fill the buffers of hyper, and two in
`server/open_files.rs`, which read and raise the limit of open files.

## Tests

From `compiler/runtime`: `cargo test -p asterion-runtime-http --target x86_64-unknown-linux-musl`.
The servers and the client are tested through programs, from `compiler/`, with
`cargo nextest run -p asterion-cli conformance::web conformance::client conformance::tls`; the last
two run the client against servers of Node, and the servers against `fetch` of Node and curl, with the certificates for tests in
`compiler/crates/asterion-cli/tests/it/files/conformance/certificates/`.

`ring` is C and assembly; its C uses only what musl and glibc share, so the C compiler of the system
builds it for musl (`compiler/runtime/.cargo/config.toml` names it).
