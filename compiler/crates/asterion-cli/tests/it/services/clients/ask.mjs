// ask.mjs <url>: asks for each line of the standard input with `fetch`, and prints the status and the size of the answer.
// After each, it asks for `/hello`, so that something that is left on the connection shows.
import { readFileSync } from "node:fs";
const [url] = process.argv.slice(2);
const ask = async (path, method, size) => {
  try {
    const body = method === "POST" ? Buffer.alloc(size, 65) : undefined;
    const answer = await fetch(url + path, { method, body, signal: AbortSignal.timeout(20000) });
    return `${answer.status} ${(await answer.arrayBuffer()).byteLength}`;
  } catch {
    return "broken off";
  }
};
for (const line of readFileSync(0, "utf8").trim().split("\n")) {
  const [path, method, size] = line.split(" ");
  const first = await ask(path, method, Number(size));
  console.log(`${line}: ${first}, then ${await ask("/hello", "GET")}`);
}
