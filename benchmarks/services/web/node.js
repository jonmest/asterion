import cluster from "node:cluster";
import { createServer } from "node:http";
import { availableParallelism } from "node:os";

// `npm install` brings the client for Postgres. Without it, only the text and the JSON are answered.
const pg = await import("pg").then((module) => module.default).catch(() => null);

const random = () => Math.floor(Math.random() * 10000) + 1;

const escaped = (text) =>
  text.replace(/[&<>"]/g, (sign) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[sign]);

function serve(port) {
  // The processes share the 16 connections that every other language has.
  const settings = { connectionString: process.env.DATABASE_URL, max: 16 / availableParallelism() };
  const pool = pg && new pg.Pool(settings);

  async function randomWorld() {
    const find = { name: "find", text: "select id::int, number::int from worlds where id = $1", values: [random()] };
    return (await pool.query(find)).rows[0];
  }

  async function many(count) {
    const worlds = [];
    for (let at = 0; at < count; at++) worlds.push(await randomWorld());
    return worlds;
  }

  async function changed(count) {
    const worlds = [];
    for (let at = 0; at < count; at++) {
      const world = { ...(await randomWorld()), number: random() };
      const text = "update worlds set number = $1 where id = $2";
      await pool.query({ name: "change", text, values: [world.number, world.id] });
      worlds.push(world);
    }
    return worlds;
  }

  async function page() {
    const { rows } = await pool.query({ name: "all", text: "select id::int, message from fortunes" });
    rows.push({ id: 0, message: "Added while the page was asked for" });
    rows.sort((one, other) => (one.message < other.message ? -1 : 1));
    const table = rows.map(({ id, message }) => `<tr><td>${id}</td><td>${escaped(message)}</td></tr>`).join("");
    return `<!DOCTYPE html><html><head><title>Fortunes</title></head><body><table><tr><th>id</th><th>message</th></tr>${table}</table></body></html>`;
  }

  async function answer(request, response) {
    const url = new URL(request.url, "http://localhost");
    const count = Math.min(Math.max(Number.parseInt(url.searchParams.get("count"), 10) || 1, 1), 100);
    const send = (type, body) => response.setHeader("content-type", type).end(body);
    const json = (value) => send("application/json", JSON.stringify(value));
    switch (url.pathname) {
      case "/text":
        return send("text/plain; charset=utf-8", "Hello, World!");
      case "/json":
        return json({ message: "Hello, World!" });
      case "/one":
        return json(await randomWorld());
      case "/many":
        return json(await many(count));
      case "/page":
        return send("text/html; charset=utf-8", await page());
      case "/changed":
        return json(await changed(count));
      default:
        return response.writeHead(404).end();
    }
  }

  const server = createServer((request, response) => {
    answer(request, response).catch((error) => {
      console.error(error);
      response.writeHead(500).end();
    });
  });
  server.listen(port, "127.0.0.1");
}

// A process of Node runs on one core, so a service has one for each.
if (cluster.isPrimary) {
  for (let core = 0; core < availableParallelism(); core++) cluster.fork();
} else {
  serve(Number(process.argv[2]));
}
