// A server that answers `/<name>` with the bytes of a case, which are odd or wrong, and prints its port. `/names` has the names.
// A step is text or bytes, a number (milliseconds to wait), "close", or "reset".
const net = require("node:net");
const zlib = require("node:zlib");
const H = "HTTP/1.1 200 OK\r\n";
const five = "content-length: 5\r\n\r\nhello";
const chunked = "transfer-encoding: chunked\r\n\r\n";
const text = Buffer.from("packed ".repeat(300));
const packed = (coding, bytes, more = "") => [`${H}content-encoding: ${coding}\r\ncontent-length: ${bytes.length}\r\n${more}\r\n`, bytes];
const gz = zlib.gzipSync(text), br = zlib.brotliCompressSync(text), zs = zlib.zstdCompressSync(text);
const bad = Buffer.from(gz); bad[bad.length - 6] ^= 0xff;
const many = (n) => H + Array.from({ length: n }, (_, i) => `x-${i}: ${i}\r\n`).join("") + five;
const cases = {
  // statuses
  plain: [H + five],
  empty: [H + "content-length: 0\r\n\r\n"],
  s201: ["HTTP/1.1 201 Created\r\n" + five],
  s204: ["HTTP/1.1 204 No Content\r\n\r\n"],
  s204_length: ["HTTP/1.1 204 No Content\r\ncontent-length: 0\r\n\r\n"],
  s204_body: ["HTTP/1.1 204 No Content\r\n" + five],
  s204_chunked: ["HTTP/1.1 204 No Content\r\n" + chunked],
  s205: ["HTTP/1.1 205 Reset Content\r\ncontent-length: 0\r\n\r\n"],
  s205_open: ["HTTP/1.1 205 Reset Content\r\n\r\n", 300, "close"],
  s206: ["HTTP/1.1 206 Partial Content\r\ncontent-range: bytes 0-4/9\r\n" + five],
  s304: ["HTTP/1.1 304 Not Modified\r\netag: \"a\"\r\n\r\n"],
  s304_length: ["HTTP/1.1 304 Not Modified\r\ncontent-length: 5\r\n\r\n"],
  s304_chunked: ["HTTP/1.1 304 Not Modified\r\n" + chunked],
  s100_first: ["HTTP/1.1 100 Continue\r\n\r\n", 50, H + five],
  s100_together: ["HTTP/1.1 100 Continue\r\n\r\n" + H + five],
  s103_twice: ["HTTP/1.1 103 Early Hints\r\nlink: </a>; rel=preload\r\n\r\n", 30, "HTTP/1.1 103 Early Hints\r\nlink: </b>\r\n\r\n", H + five],
  s102_many: [..."x".repeat(30)].map(() => "HTTP/1.1 102 Processing\r\n\r\n").concat(H + five),
  s101: ["HTTP/1.1 101 Switching Protocols\r\nupgrade: other\r\nconnection: upgrade\r\n\r\n", 200, "close"],
  s299: ["HTTP/1.1 299 Odd\r\n" + five],
  s404: ["HTTP/1.1 404 Not Found\r\n" + five],
  s600: ["HTTP/1.1 600 Odd\r\n" + five],
  s999: ["HTTP/1.1 999 Odd\r\n" + five],
  s099: ["HTTP/1.1 099 Odd\r\n" + five],
  s20: ["HTTP/1.1 20 Odd\r\n" + five],
  no_reason: ["HTTP/1.1 200 \r\n" + five],
  no_reason_no_space: ["HTTP/1.1 200\r\n" + five],
  reason_utf8: ["HTTP/1.1 200 très bien\r\n" + five],
  old_close: ["HTTP/1.0 200 OK\r\n\r\nhello", "close"],
  old_kept: ["HTTP/1.0 200 OK\r\nconnection: keep-alive\r\n" + five],
  old_length: ["HTTP/1.0 200 OK\r\n" + five, "close"],
  version_2: ["HTTP/2.0 200 OK\r\n" + five],
  version_12: ["HTTP/1.2 200 OK\r\n" + five],
  lower: ["http/1.1 200 OK\r\n" + five],
  icy: ["ICY 200 OK\r\n" + five],
  line_first: ["\r\n" + H + five],
  no_http: ["hello world\r\n", "close"],
  ssh: ["SSH-2.0-OpenSSH_9.6\r\n"],
  // line ends and headers
  lf_only: ["HTTP/1.1 200 OK\ncontent-length: 5\n\nhello"],
  folded: [H + "x-a: one\r\n two\r\n" + five],
  space_before_colon: [H + "x-a : one\r\n" + five],
  no_colon: [H + "x-a\r\n" + five],
  no_name: [H + ": one\r\n" + five],
  nul: [H + "x-a: o\0ne\r\n" + five],
  cr_inside: [H + "x-a: o\rne\r\n" + five],
  latin1: [H, Buffer.from("x-a: \xe4\r\n", "latin1"), five],
  utf8: [H, Buffer.from("x-a: ä\r\n"), five],
  tabs: [H + "x-a:\t one \t \r\n" + five],
  empty_value: [H + "x-a:\r\n" + five],
  twice: [H + "x-a: 1\r\nx-a: 2\r\n" + five],
  many_99: [many(98)],
  many_101: [many(101)],
  many_150: [many(150)],
  many_900: [many(900)],
  large_15k: [H + `x-a: ${"a".repeat(15000)}\r\n` + five],
  large_20k: [H + `x-a: ${"a".repeat(20000)}\r\n` + five],
  large_70k: [H + `x-a: ${"a".repeat(70000)}\r\n` + five],
  slow_head: [..."HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhello"].flatMap((c) => [c, 3]),
  // lengths
  length_twice_same: [H + "content-length: 5\r\n" + five],
  length_list_same: [H + "content-length: 5, 5\r\n\r\nhello"],
  length_twice_other: [H + "content-length: 6\r\n" + five, 100, "close"],
  length_negative: [H + "content-length: -5\r\n\r\nhello", "close"],
  length_plus: [H + "content-length: +5\r\n\r\nhello", "close"],
  length_hex: [H + "content-length: 0x5\r\n\r\nhello", "close"],
  length_empty: [H + "content-length:\r\n\r\nhello", "close"],
  length_huge: [H + "content-length: 99999999999999999999999\r\n\r\nhello", "close"],
  length_short: [H + "content-length: 9\r\n\r\nhello", "close"],
  length_short_reset: [H + "content-length: 9\r\n\r\nhello", 100, "reset"],
  length_long: [H + "content-length: 5\r\n\r\nhelloEXTRA"],
  length_and_answer: [H + five + "HTTP/1.1 200 OK\r\ncontent-length: 6\r\n\r\nSTOLEN"],
  length_and_chunks: [H + "content-length: 3\r\n" + chunked + "5\r\nhello\r\n0\r\n\r\n"],
  until_close: [H + "\r\nhello", 50, " and more", "close"],
  until_reset: [H + "\r\nhello", 100, "reset"],
  close_says: [H + "connection: close\r\n" + five, "close"],
  close_says_only: [H + "connection: close\r\n" + five],
  close_silently: [H + five, "close"],
  // chunks
  chunks: [H + chunked + "5\r\nhello\r\n", 30, "6\r\n world\r\n0\r\n\r\n"],
  chunks_bytes: [H + chunked, ...[..."5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"].flatMap((c) => [c, 2])],
  chunk_extension: [H + chunked + "5;a=b;c=\"d;e\"\r\nhello\r\n0;x\r\n\r\n"],
  chunk_zeros: [H + chunked + "00005\r\nhello\r\n000\r\n\r\n"],
  chunk_upper: [H + chunked + "A\r\nhellohello\r\n0\r\n\r\n"],
  chunk_space: [H + chunked + "5  \r\nhello\r\n0\r\n\r\n"],
  chunk_0x: [H + chunked + "0x5\r\nhello\r\n0\r\n\r\n", 50, "close"],
  chunk_lf: [H + chunked + "5\nhello\n0\n\n", 50, "close"],
  chunk_huge: [H + chunked + "ffffffffffffffffff\r\nhello", 50, "close"],
  chunk_too_long: [H + chunked + "5\r\nhelloo\r\n0\r\n\r\n", 50, "close"],
  chunk_cut: [H + chunked + "9\r\nhello", "close"],
  chunk_none: [H + chunked, "close"], chunk_none_later: [H + chunked, 50, "close"], chunk_none_reset: [H + chunked, 50, "reset"], chunk_none_reset_now: [H + chunked, "reset"],
  length_none: [H + "content-length: 9\r\n\r\n", "close"], length_none_reset: [H + "content-length: 9\r\n\r\n", 50, "reset"], open_none_reset: [H + "\r\n", 50, "reset"],
  chunk_no_end: [H + chunked + "5\r\nhello\r\n", "close"],
  chunk_half_end: [H + chunked + "5\r\nhello\r\n0\r\n", "close"],
  trailers: [H + "trailer: x-sum\r\n" + chunked + "5\r\nhello\r\n0\r\nx-sum: 7\r\nx-more: 8\r\n\r\n"],
  trailers_bad: [H + chunked + "5\r\nhello\r\n0\r\nx sum 7\r\n\r\n", 50, "close"],
  encoding_gzip: [H + "transfer-encoding: gzip, chunked\r\n\r\n" + gz.length.toString(16) + "\r\n", gz, "\r\n0\r\n\r\n", 50, "close"],
  encoding_identity: [H + "transfer-encoding: identity\r\n" + five, 50, "close"],
  encoding_twice: [H + "transfer-encoding: chunked\r\n" + chunked + "5\r\nhello\r\n0\r\n\r\n", 50, "close"],
  encoding_upper: [H + "Transfer-Encoding: Chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n"],
  // packed
  gzip: packed("gzip", gz),
  gzip_upper: packed("GZIP", gz),
  gzip_x: packed("x-gzip", gz),
  gzip_bad_sum: packed("gzip", bad),
  gzip_cut: packed("gzip", gz.subarray(0, 30)),
  gzip_two: packed("gzip", Buffer.concat([gz, gz])),
  gzip_rest: packed("gzip", Buffer.concat([gz, Buffer.from("rest")])),
  gzip_zeros: packed("gzip", Buffer.concat([gz, Buffer.alloc(8)])),
  gzip_nothing: packed("gzip", Buffer.alloc(0)),
  gzip_not: packed("gzip", text),
  gzip_204: ["HTTP/1.1 204 No Content\r\ncontent-encoding: gzip\r\n\r\n"],
  gzip_304: ["HTTP/1.1 304 Not Modified\r\ncontent-encoding: gzip\r\ncontent-length: 99\r\n\r\n"],
  gzip_chunks: [H + "content-encoding: gzip\r\n" + chunked, ...[...gz].map((b) => Buffer.concat([Buffer.from("1\r\n"), Buffer.from([b]), Buffer.from("\r\n")])), "0\r\n\r\n"],
  deflate: packed("deflate", zlib.deflateSync(text)),
  deflate_raw: packed("deflate", zlib.deflateRawSync(text)),
  br: packed("br", br),
  br_cut: packed("br", br.subarray(0, 10)),
  zstd: packed("zstd", zs),
  zstd_cut: packed("zstd", zs.subarray(0, 12)),
  zstd_two: packed("zstd", Buffer.concat([zs, zs])),
  gzip_br: packed("gzip, br", zlib.brotliCompressSync(gz)),
  gzip_br_lines: packed("gzip", zlib.brotliCompressSync(gz), "content-encoding: br\r\n"),
  packed_identity: packed("identity", text),
  packed_unknown: packed("foo", text),
  packed_empty: packed("", text),
  packed_aws: packed("aws-chunked", text),
  // ends
  close_at_once: ["close"], reset_at_once: ["reset"],
  half_head: ["HTTP/1.1 200 OK\r\nconte", "close"],
  half_head_reset: ["HTTP/1.1 200 OK\r\nconte", 50, "reset"],
  stalls: [H + "content-length: 9\r\n\r\nhello"],
  s408: ["HTTP/1.1 408 Request Timeout\r\nconnection: close\r\n" + five, "close"],
  s401: ["HTTP/1.1 401 Unauthorized\r\nwww-authenticate: Basic realm=\"a\"\r\nwww-authenticate: Bearer\r\n" + five],
  s503_later: ["HTTP/1.1 503 Busy\r\nretry-after: 1\r\n" + five],
  cookies: [H + "set-cookie: a=1; Path=/\r\nset-cookie: b=2, 3; Expires=Wed, 21 Oct 2037 07:28:00 GMT\r\n" + five],
};

const own = (text) => [`${H}content-length: ${text.length}\r\n\r\n${text}`];
cases.names = own(JSON.stringify(Object.keys(cases)));
cases.next = own("next");

async function answer(socket, steps) {
  for (const step of steps) {
    if (typeof step === "number") await new Promise((done) => setTimeout(done, step));
    else if (step === "close") socket.end();
    else if (step === "reset") socket.resetAndDestroy();
    else if (!socket.destroyed) socket.write(step);
  }
}

const server = net.createServer((socket) => {
  socket.setNoDelay(true).on("error", () => {});
  let kept = "";
  let before = Promise.resolve();
  socket.on("data", (part) => {
    kept += part.toString("latin1");
    // Each request is only a head.
    for (let end = kept.indexOf("\r\n\r\n"); end >= 0; end = kept.indexOf("\r\n\r\n")) {
      const [method, path] = kept.split(" ");
      kept = kept.slice(end + 4);
      const all = cases[path.slice(1)];
      const steps = method === "HEAD" ? [H + "content-length: 5\r\n\r\n"] : all;
      before = before.then(() => answer(socket, steps));
    }
  });
});
server.listen(0, "127.0.0.1", () => console.log(server.address().port));
