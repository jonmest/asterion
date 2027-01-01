// Sends requests that are odd or wrong, as bytes, to the server at `PORT`, and prints the outcome of each: every status with
// the size of its body, `x` for `connection: close`, `c` for chunks, and what became of the connection, 1.5 s after the last
// byte came. A step is bytes, a number (milliseconds to wait), or "FIN" for the end of the own side.
const net = require("node:net");
const h = "host: a\r\n", get = (path = "/hello", more = "") => `GET ${path} HTTP/1.1\r\n${h}${more}\r\n`;
const post = (more, body = "", path = "/count") => `POST ${path} HTTP/1.1\r\n${h}${more}\r\n${body}`;
const five = "content-length: 5\r\n", ch = "transfer-encoding: chunked\r\n";
const heads = (n) => Array.from({ length: n }, (_, i) => `x-${i}: ${i}\r\n`).join("");
const cases = {
  get: [get()],
  get_close: [get("/hello", "connection: close\r\n")],
  get_close_upper: [get("/hello", "Connection: Close\r\n")],
  get_close_list: [get("/hello", "connection: keep-alive, close\r\n")],
  head: [`HEAD /hello HTTP/1.1\r\n${h}\r\n`],
  options: [`OPTIONS /hello HTTP/1.1\r\n${h}\r\n`],
  options_star: [`OPTIONS * HTTP/1.1\r\n${h}\r\n`],
  trace: [`TRACE /hello HTTP/1.1\r\n${h}\r\n`],
  brew: [`BREW /hello HTTP/1.1\r\n${h}\r\n`],
  connect: [`CONNECT a:443 HTTP/1.1\r\n${h}\r\n`],
  lower_method: [`get /hello HTTP/1.1\r\n${h}\r\n`],
  old: ["GET /hello HTTP/1.0\r\n\r\n"],
  old_kept: ["GET /hello HTTP/1.0\r\nconnection: keep-alive\r\n\r\n"],
  old_chunks: ["GET /parts/2 HTTP/1.0\r\n\r\n"],
  version_12: [`GET /hello HTTP/1.2\r\n${h}\r\n`],
  version_2: [`GET /hello HTTP/2.0\r\n${h}\r\n`],
  version_none: ["GET /hello\r\n\r\n"],
  preface: ["PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n", Buffer.from([0, 0, 0, 4, 0, 0, 0, 0, 0])],
  tls_hello: [Buffer.from("16030100a5010000a10303", "hex"), Buffer.alloc(160, 7)],
  garbage: ["\x01\x02\x03\r\n\r\n"],
  nothing_fin: ["FIN"],
  half_head_fin: ["GET /hello HTTP/1.1\r\nho", "FIN"],
  lines_first: ["\r\n\r\n" + get()],
  bytes: [...get()].flatMap((c) => [c, 1]),
  lf_only: ["GET /hello HTTP/1.1\nhost: a\n\n"],
  two_spaces: [`GET  /hello HTTP/1.1\r\n${h}\r\n`],
  space_in_path: [`GET /he llo HTTP/1.1\r\n${h}\r\n`],
  // hosts and headers
  no_host: ["GET /hello HTTP/1.1\r\n\r\n"],
  two_hosts: [`GET /hello HTTP/1.1\r\n${h}host: b\r\n\r\n`],
  empty_host: ["GET /hello HTTP/1.1\r\nhost:\r\n\r\n"],
  odd_host: ["GET /hello HTTP/1.1\r\nhost: a b\r\n\r\n"],
  absolute: [`GET http://b.example/hello HTTP/1.1\r\n${h}\r\n`],
  absolute_https: [`GET https://b.example/hello HTTP/1.1\r\n${h}\r\n`],
  space_before_colon: [get("/hello", "x-a : 1\r\n")],
  folded: [get("/hello", "x-a: 1\r\n 2\r\n")],
  no_colon: [get("/hello", "x-a\r\n")],
  no_name: [get("/hello", ": 1\r\n")],
  nul: [get("/hello", "x-a: 1\0\r\n")],
  cr: [get("/hello", "x-a: 1\r2\r\n")],
  latin1: [Buffer.from(get("/hello", "x-a: \xe4\r\n"), "latin1")],
  underscore: [get("/hello", "x_a: 1\r\n")],
  quote_name: [get("/hello", "x\"a: 1\r\n")],
  heads_90: [get("/hello", heads(90))],
  heads_120: [get("/hello", heads(120))],
  heads_300: [get("/hello", heads(300))],
  head_20k: [get("/hello", `x-a: ${"a".repeat(20000)}\r\n`)],
  // Larger than what the server reads at once, so that it never has all of it.
  head_1m: [get("/hello", `x-a: ${"a".repeat(1000000)}\r\n`)],
  url_10k: [get(`/hello?${"a".repeat(10000)}`)],
  url_1m: [get(`/hello?${"a".repeat(1000000)}`)],
  // paths
  path_fragment: [get("/hello#a")],
  path_wrong_code: [get("/hello%zz")],
  path_two_slashes: [get("//hello")],
  path_dots: [get("/a/../hello")],
  path_dot: [get("/./hello")],
  path_nul: [get("/hello%00")],
  path_utf8: [Buffer.from(get("/hellö"))],
  path_quotes: [get('/hello?a="<>`{}|^')],
  path_question: [get("/hello?")],
  no_slash: [get("hello")],
  // bodies
  post: [post(five, "hello")],
  post_later: [post(five), 100, "he", 100, "llo"],
  post_none: [post("")],
  post_zero: [post("content-length: 0\r\n")],
  post_long: [post(five, "helloGET /hello HTTP/1.1\r\nhost: a\r\n\r\n")],
  post_extra_junk: [post(five, "hello\r\n")],
  post_short_fin: [post(five, "he"), "FIN"],
  get_body: [get("/hello", five) + "hello" + get()],
  get_chunks: [get("/hello", ch) + "5\r\nhello\r\n0\r\n\r\n" + get()],
  length_plus: [post("content-length: +5\r\n", "hello")],
  length_minus: [post("content-length: -5\r\n", "hello")],
  length_hex: [post("content-length: 0x5\r\n", "hello")],
  length_twice: [post(five + five, "hello")],
  length_list: [post("content-length: 5, 5\r\n", "hello")],
  length_other: [post(five + "content-length: 4\r\n", "hello")],
  length_empty: [post("content-length:\r\n", "")],
  length_space: [post("content-length: 5 5\r\n", "hello")],
  length_huge: [post("content-length: 99999999999999999999999\r\n", "hello")],
  length_10g: [post("content-length: 10000000000\r\n", "hello", "/echo")],
  chunks: [post(ch, "5\r\nhello\r\n"), 50, "1\r\na\r\n0\r\n\r\n"],
  chunks_bytes: [post(ch), ...[..."5\r\nhello\r\n0\r\n\r\n"].flatMap((c) => [c, 1])],
  chunks_trailer: [post(ch, "5\r\nhello\r\n0\r\nx-a: 1\r\n\r\n") + get()],
  chunks_extension: [post(ch, "5;a=b\r\nhello\r\n0\r\n\r\n")],
  chunks_wrong_size: [post(ch, "zz\r\nhello\r\n0\r\n\r\n")],
  chunks_wrong_end: [post(ch, "5\r\nhelloX\r\n0\r\n\r\n")],
  chunks_huge: [post(ch, "fffffffffffffffff\r\nhello")],
  chunks_minus: [post(ch, "-5\r\nhello\r\n0\r\n\r\n")],
  chunks_lf: [post(ch, "5\nhello\n0\n\n")],
  chunks_cut_fin: [post(ch, "5\r\nhe"), "FIN"],
  chunks_no_end_fin: [post(ch, "5\r\nhello\r\n"), "FIN"],
  chunks_echo_wrong: [post(ch, "5\r\nhello\r\nzz\r\n", "/echo")],
  both: [post(five + ch, "5\r\nhello\r\n0\r\n\r\n") + get()],
  encoding_gzip: [post("transfer-encoding: gzip\r\n", "hello")],
  encoding_both: [post("transfer-encoding: gzip, chunked\r\n", "5\r\nhello\r\n0\r\n\r\n")],
  encoding_last: [post("transfer-encoding: chunked, gzip\r\n", "5\r\nhello\r\n0\r\n\r\n")],
  encoding_odd: [post("transfer-encoding: xchunked\r\n", "5\r\nhello\r\n0\r\n\r\n")],
  encoding_tab: [post("transfer-encoding:\tchunked\r\n", "5\r\nhello\r\n0\r\n\r\n")],
  encoding_old: ["POST /count HTTP/1.0\r\n" + ch + "\r\n5\r\nhello\r\n0\r\n\r\n"],
  encoding_twice: [post(ch + ch, "5\r\nhello\r\n0\r\n\r\n")],
  // expect
  expect: [post(five + "expect: 100-continue\r\n"), 300, "hello"],
  expect_upper: [post(five + "Expect: 100-Continue\r\n"), 300, "hello"],
  expect_together: [post(five + "expect: 100-continue\r\n", "hello")],
  expect_nothing: [post("content-length: 0\r\nexpect: 100-continue\r\n")],
  expect_get: [get("/hello", "expect: 100-continue\r\n")],
  expect_odd: [post(five + "expect: tea\r\n", "hello")],
  expect_old: ["POST /count HTTP/1.0\r\ncontent-length: 5\r\nexpect: 100-continue\r\n\r\n", 200, "hello"],
  expect_early: [post("content-length: 3000000\r\nexpect: 100-continue\r\n", "", "/early")],
  expect_large: [post("content-length: 5000000\r\nexpect: 100-continue\r\n", "", "/echo")],
  early: [post(five, "hello", "/early") + get()],
  early_later: [post(five, "", "/early"), 200, "hello" + get()],
  // the ends
  get_fin: [get(), "FIN"],
  slow_fin: [get("/holds?ms=300"), "FIN"],
  post_fin: [post(five, "hello"), "FIN"],
  pipelined: [get() + get() + get()],
  pipelined_slow: [get("/holds?ms=200") + get() + get("/hello", "connection: close\r\n")],
  pipelined_fin: [get("/holds?ms=200") + get(), "FIN"],
  pipelined_post: [post(five, "hello") + get() + post(ch, "2\r\nab\r\n0\r\n\r\n") + get()],
  pipelined_100: [get().repeat(100)],
  after_404: [get("/nothing") + get()],
  post_404: [post(five, "hello", "/nothing") + get()],
  post_405: [post(five, "hello", "/hello") + get()],
  // other protocols
  h2c: [get("/hello", "connection: Upgrade, HTTP2-Settings\r\nupgrade: h2c\r\nHTTP2-Settings: AAEAAEAAAAIAAAAAAAMAAAAAAAQBAAAAAAUAAEAAAAYABgAA\r\n")],
  h2c_post: [post(five + "connection: Upgrade, HTTP2-Settings\r\nupgrade: h2c\r\nHTTP2-Settings: AAEAAEAAAAIAAAAAAAMAAAAAAAQBAAAAAAUAAEAAAAYABgAA\r\n", "hello")],
  upgrade_odd: [get("/hello", "connection: upgrade\r\nupgrade: tea\r\n") + get()],
  upgrade_socket: [get("/hello", "connection: upgrade\r\nupgrade: websocket\r\nsec-websocket-version: 13\r\nsec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\n") + get()],
  s204: [get("/status/204") + get()], s304: [get("/status/304") + get()], s205: [get("/status/205") + get()],
  s204_empty: [get("/status/204?empty") + get()], s200_empty: [get("/status/200?empty") + get()],
  head_parts: ["HEAD /parts/2 HTTP/1.1\r\n" + h + "\r\n" + get()], head_status: ["HEAD /status/404 HTTP/1.1\r\n" + h + "\r\n" + get()],
  head_204: ["HEAD /status/204 HTTP/1.1\r\n" + h + "\r\n" + get()],
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// The server closes these at once and says nothing. If more had come by then, the system tells the client with a reset, and
// otherwise with an end: which of the two is a matter of time.
const EITHER = new Set([cases.preface]);
async function outcome(port, steps) {
  const socket = net.connect({ port, host: "127.0.0.1", allowHalfOpen: true });
  let came = Buffer.alloc(0), end = "open", since = Date.now();
  socket.on("data", (d) => { came = Buffer.concat([came, d]); since = Date.now(); }).on("end", () => { if (end === "open") end = "closed"; since = 0; }).on("error", (e) => { if (e.code === "ECONNRESET") end = "reset"; else if (end === "open") end = e.code; });
  await new Promise((r) => socket.once("connect", r).once("error", r));
  for (const step of steps) {
    if (typeof step === "number") await wait(step);
    else if (step === "FIN") socket.end();
    else if (!socket.destroyed) socket.write(step);
  }
  since = Date.now();
  while (end === "open" && Date.now() - since < 1500) await wait(10);
  socket.destroy();
  if (EITHER.has(steps) && came.length === 0 && end === "reset") end = "closed";
  return `${shown(came)} ${end}`;
}
/** The answers in what came, as one that knows the methods would cut them: by length or chunks. */
function shown(came) {
  const out = [];
  let i = 0;
  while (i < came.length) {
    const end = came.indexOf("\r\n\r\n", i);
    const head = came.subarray(i, end < 0 ? undefined : end).toString("latin1");
    const status = /^HTTP\/1\.[01] (\d+)/.exec(head)?.[1];
    if (!status) { out.push(`junk(${came.length - i} ${JSON.stringify(head.slice(0, 30))})`); break; }
    i = end < 0 ? came.length : end + 4;
    const length = /^content-length: *(\d+)/im.exec(head)?.[1], chunked = /^transfer-encoding: *chunked/im.test(head);
    let size = 0, how = "";
    if (chunked) {
      how = "c";
      for (;;) { const line = came.indexOf("\r\n", i); if (line < 0) { how = "cut"; i = came.length; break; } const n = parseInt(came.subarray(i, line), 16); if (Number.isNaN(n)) { how = "?"; break; } i = line + 2 + n + 2; size += n; if (!n) break; }
    } else if (length !== undefined && !came.subarray(i, i + 5).equals(Buffer.from("HTTP/")) && came.length > i) { size = +length; i += size; if (i > came.length) how = "cut"; }
    else if (length === undefined && !/^(1|204|304)/.test(status)) { how = "~"; size = came.length - i; i = came.length; }
    const range = /^content-range: *(.*)/im.exec(head)?.[1], closes = /^connection: *close/im.test(head);
    out.push(status + (status[0] === "4" || status[0] === "5" ? "" : `(${size}${how})`) + (range ? `[${range}]` : "") + (closes ? "x" : ""));
  }
  const same = [];
  for (const one of out) { const last = same.at(-1); if (last?.[0] === one) last[1]++; else same.push([one, 1]); }
  return same.map(([one, n]) => (n > 1 ? `${n}*${one}` : one)).join(" ") || "nothing";
}

(async () => {
  const work = Object.entries(cases);
  const outcomes = new Map(work.map(([name]) => [name, ""]));
  const one = async () => {
    for (let next = work.shift(); next; next = work.shift()) {
      outcomes.set(next[0], await outcome(process.env.PORT, next[1]));
    }
  };
  await Promise.all(Array.from({ length: 24 }, one));
  for (const [name, text] of outcomes) console.log(`${name}: ${text}`);
})();
