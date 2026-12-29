// cuts.mjs <port> <to> <seed>: a proxy of TCP that splits, joins, and delays what goes through it, and ends most connections
// in some way after some bytes, by chance. `cuts.mjs judge <asked> <did>` says where a client and a server that talked
// through it believe different things.
import { readFileSync } from "node:fs";
import net from "node:net";

const ENDS = ["close", "reset", "reset to the client", "reset to the server", "half", "silence"];

function chance(state) {
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

function serve(port, to, seed) {
  let count = 0;
  const server = net.createServer({ allowHalfOpen: true }, (client) => {
    count += 1;
    const random = chance(seed * 100003 + count);
    const target = net.connect({ port: to, host: "127.0.0.1", allowHalfOpen: true });
    const end = random() < 0.15 ? null : ENDS[Math.floor(random() * ENDS.length)];
    const [cut, after] = [random() < 0.5 ? "up" : "down", Math.floor(10 ** (random() * 5.5))];
    // What was allowed went out, and nothing goes on after that.
    let stops = false;
    const both = (time) => setTimeout(() => [client, target].forEach((side) => side.destroy()), time);
    const ways = {
      close: () => [client.end(), target.end(), both(20)],
      reset: () => [client.resetAndDestroy(), target.resetAndDestroy()],
      "reset to the client": () => [client.resetAndDestroy(), target.end(), both(200)],
      "reset to the server": () => [target.resetAndDestroy(), client.end(), both(200)],
      half: () => [(cut === "up" ? target : client).end(), both(1500)],
      silence: () => both(4000),
    };
    const pass = (from, into, way) => {
      let kept = Buffer.alloc(0);
      let [went, timer, over] = [0, null, false];
      const later = () => (timer ??= setTimeout(flush, random() < 0.8 ? 0 : random() * 15));
      const flush = () => {
        timer = null;
        if (stops) return;
        if (end && way === cut && went + kept.length >= after) {
          stops = true;
          into.write(kept.subarray(0, after - went));
          setTimeout(ways[end], random() < 0.5 ? 0 : 5);
          return;
        }
        const most = random() < 0.3 ? 40 : random() < 0.5 ? 5000 : Infinity;
        const size = Math.min(kept.length, most === Infinity ? kept.length : 1 + Math.floor(random() * most));
        if (size > 0) into.write(kept.subarray(0, size));
        went += size;
        kept = kept.subarray(size);
        if (kept.length > 0) later();
        else if (over) into.end();
      };
      from.on("data", (part) => { kept = Buffer.concat([kept, part]); later(); });
      from.on("end", () => { over = true; later(); });
      from.on("error", () => { if (!stops) { stops = true; into.resetAndDestroy(); } });
    };
    pass(client, target, "up");
    pass(target, client, "down");
  });
  server.listen(port, "127.0.0.1");
}

function judge(asked, did) {
  const lines = (file) => readFileSync(file, "utf8").trim().split("\n").map((line) => line.split(" "));
  const times = {};
  const wrong = [];
  for (const [, number, right] of lines(did)) {
    times[number] = (times[number] ?? 0) + 1;
    if (right !== "true") wrong.push(`the server took another body for ${number}`);
  }
  const all = lines(asked);
  for (const [, number, method, end] of all) {
    const done = times[number] ?? 0;
    if (end === "wrong") wrong.push(`${number} got another answer`);
    if (end === "right" && done === 0) wrong.push(`${number} got an answer and was not done`);
    if (end === "untouched" && done > 0) wrong.push(`${number} was done, and the client says that nothing was sent`);
    if (method === "post" && done > 1) wrong.push(`${number} must not be sent twice, and was done ${done} times`);
  }
  if (all.length !== 400) wrong.push(`${all.length} of 400 requests ended`);
  if (wrong.length > 0) console.log(wrong.join("\n"));
  process.exitCode = wrong.length > 0 ? 1 : 0;
}

const [first, second, third] = process.argv.slice(2);
if (first === "judge") judge(second, third);
else serve(Number(first), Number(second), Number(third));
