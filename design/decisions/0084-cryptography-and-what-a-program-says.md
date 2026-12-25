# 0084 — Cryptography, and What a Program Says About Itself

**Date:** 2026-12-23

**Status:** Decided. It is the part `std/crypto` and `std/observe` of the new library (decision 0074), in place of the modules of 0032, 0039, 0041, and 0045, whose reasons still hold where nothing here says otherwise.

## Context
`std/crypto` had ten modules, and three of them had the same functions. Beside `seal`, where nothing can be chosen, there was one that took a nonce. A token that the library made with little did not pass its own check. `std/log`, which every program needs, pulled in all of HTTP, because it also had the function for requests.

## Cryptography: few functions, and none that takes a nonce
- **`Key` hides bytes, and there is no second way.** `std/crypto/aead`, `std/crypto/agreement`, and the kind `X25519` go to `design/later/key-agreement.md`. No program used them, and each of them has a parameter that ends the secrecy if it is wrong. The runtime library loses what they needed, so it has one algorithm for hiding bytes.
- **Changing a key is a setting and not code.** The text of a key can have several keys: the first one seals, each of them opens. Other libraries have a list of keys, or a parameter for old ones, as our sessions had. Then each program has to be written for it, and the ones that are not find out on the day when a key was stolen. The price is that one text can have two secrets, and that opening something wrong takes as many tries as there are keys.
- **Streams are sealed as Tink does it** (`AES256_GCM_HKDF_4KB`), and not in a way of our own, because leaving out the last part of a backup is a mistake that nobody sees. Another library can open what we seal, and we compared both directions with `tink-go`. The segments have 4 KiB and not 1 MiB: an `Array[u8]` takes 8 bytes for each of its bytes, so a segment of 1 MiB was several arrays of 8 MiB.
- **A pair of keys has its functions behind the dot**, `key.sign(bytes)`. Without a scheme, ECDSA is written as DER, as OpenSSL, Go, Java, and Python have it. Tokens and browsers want the two numbers one after the other, so tokens say so themselves.
- **A file that is no key says what to do.** A plain “this is no key” for a file with a password sends people to a search engine. The message has the command of OpenSSL, and never anything of the file.
- **One sign for what is hidden:** `Key(***)`, as `Secret` and the headers of HTTP have it, so that whoever looks through a log for hidden things looks for one text.
- **RSA keys that can be calculated are refused** (ROCA, CVE-2017-15361). It is one loop over 17 primes, the public suite has the case, and nobody would look for it.
- **A private RSA key signs once when it is read**, which takes about a millisecond. The format has eight numbers that belong together, and a file with a damaged one was taken as a key and ended the program at its first signature.

## Tokens
- **One type of key**, `TokenKey`, which knows its algorithm, its issuer, and its name. There were two, and five functions to change them. `sign` writes the issuer, so what is made with three words passes the check.
- **Nothing but the end can be left out of the check.** `Rules` had a field for each check, and a program that turned one off to get on looked right for ever. The audience is a parameter without a default value.
- **A minute of tolerance is the default**, because clocks differ and everybody sets it in the first week.
- **A key that says what it is for is believed**: `use`, `key_ops`, and `alg` with its curve. These were the five cases of the public suite that failed, together with the RSA key above. An `issuer` in a key is believed only if it is the one whose set it is: before, a set could have a key for the tokens of somebody else.

## Logs
- **`std/observe/log` needs no HTTP.** What goes around a request is in `std/net/http/observed`. The compiler reads 49 files with 10,190 lines for a program with one line of log, and read 71 with 16,290 before; the prelude alone is 16 with 4,916. Of JSON, it takes only the part that writes.
- **What comes too often is left out, but not what a service says of the requests that it answers.** Others take a sample of everything (zap: the first hundred, then every hundredth). Then a request that somebody looks for is not there. So only warnings and errors are counted by their message, and anything else only if it is the same to the last field. The levels say which one is a mistake that repeats and which one is a record. An entry about a request with status 500 is an error like others: when everything fails, a hundred of them a second and their number say as much as all of them, and the numbers of `measured` have every one.
- **A reader that stops does not stop the program.** A pipe that is full blocks the write, and one thread after the other, until a service that is fine hangs because of its log. After a second, text is lost and counted. Go, Rust, and Java hang here. A queue with a thread of its own would not lose anything in a short pause, but it loses the last lines of a program that crashes, which are the ones that matter.
- **One operation, as before.** A second one that asks for the level first would save 50 ns of the 200 to 400 that an entry takes which nobody writes, and each handler of a test would have a clause more.

## Numbers and traces
- **The names are those of OpenTelemetry**, `http_server_request_duration_seconds` and not `http_request_duration_seconds`, with its labels and its ranges, so that the pages of others work. A counter has to end with `_total`: `promtool` finds everything else wrong, and OpenMetrics does not take it.
- **A metric is called by its dot**, `orders.count()`, so a gauge has no `count`. The separate function that added more than one is a parameter.
- **2000 values of labels, and the rest together.** The number and the label `otel_metric_overflow` are those of OpenTelemetry. A panic would let a stranger end the service, and forgetting old values would make counters go down.
- **The name of a span is the method and not the path**, because tools count by name. The path is a field. The route would be better, and needs that the request knows it.
- **What a service cannot know is not written.** The conventions ask for `url.scheme` of a request that came, but TLS mostly ends in front of a service, so it would say `http` for a page that everybody sees with `https`. The histogram of a service has no `error_type`, because that would be the status once more. For the requests that a program sends, it tells a server that does not answer from one that refuses.
- **A trace that is not kept says so to the next service.** Before, it said nothing, and the next one began a trace of its own without a start. Whether a new trace is kept follows from its ID, as OpenTelemetry has it, and not from another random number.
- **What a stranger writes is bounded:** 512 bytes of `tracestate`, which is the least that the standard asks to pass on, and 1000 characters of the path, because 10000 spans can wait with it. A `tracestate` with characters that a header cannot have is dropped: it made every request fail that the service itself sent.
- **An address has no query and no password**, also in the text of a failure and in the log of `traces_sent`, because collectors take their key there.
- **Spans wait for a collector that is away**, 10000 of them, and the pause doubles up to 30 seconds. A collector that starts again takes seconds, and until now everything in these seconds was gone.

## What is not there
- **A route for `Inspect`.** Who may see it is different in each service, and a route that the library closes with a word is one that the internet finds. The module says to listen at an address that only the machine itself reaches.
- **Sending numbers and entries as OTLP.** Collectors ask for the page of Prometheus and read the lines of the standard error. It is one more protocol for the same numbers.
- **Encrypted tokens, bcrypt, scrypt, and new RSA keys**, for the reasons in 0041.

## Costs
- No package is new.
- Counting what comes too often takes 1.5 microseconds of the 7.5 that an entry with two fields takes. A counter takes what it took before.
- A write to the standard error asks the system first whether there is room, if that is a pipe: one call more for each line.

## Reconsider if
- An `Array[u8]` takes one byte for each byte. Then larger segments are faster, which is another format.
- A request knows its route: then it belongs into the numbers and the names of spans.
