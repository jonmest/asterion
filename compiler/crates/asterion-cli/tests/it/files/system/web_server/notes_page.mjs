// Drives the notes page of `examples/notes_web` in headless Chrome over the DevTools protocol, with
// no packages: two tabs, a form with two wrong fields, add, search, change, delete, live updates,
// the service stopped and started again, the first page that the service writes, and a console
// without errors. `notes_page.rs` builds the
// examples and runs it with these variables:
//   CHROME   the browser
//   SERVICE  `dist/main.js` of `examples/notes_api`
//   PAGE     the folder of `examples/notes_web`, after `asterion build`
//   WORK     an empty folder for the notes and the profile of the browser
// It prints one line for each step, and exits with 1 at the first step that fails.
import { spawn } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { createServer } from "node:net";
import path from "node:path";

const { CHROME, SERVICE, PAGE, WORK } = process.env;
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const started = Date.now();
const children = new Set();
const stopAll = () => {
  for (const child of children) if (child.exitCode === null) child.kill("SIGKILL");
};
process.on("exit", stopAll);

const step = (text) => console.log(`${((Date.now() - started) / 1000).toFixed(1)}s ${text}`);
const check = (holds, what) => {
  if (!holds) throw new Error(`does not hold: ${what}`);
};

// Waits until `test` gives something true, or fails after `ms`.
async function until(test, what, ms = 4000) {
  const end = Date.now() + ms;
  for (;;) {
    try {
      const value = await test();
      if (value) return value;
    } catch {
      // Not yet.
    }
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await sleep(25);
  }
}

// A port that no program listens on now.
const freePort = () =>
  new Promise((done, fail) => {
    const server = createServer();
    server.on("error", fail);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => done(port));
    });
  });

function start(command, args, env = {}) {
  const child = spawn(command, args, {
    env: { ...process.env, ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  child.out = "";
  child.stdout.on("data", (data) => (child.out += data));
  child.stderr.on("data", (data) => (child.out += data));
  children.add(child);
  return child;
}

async function stop(child) {
  if (child.exitCode === null) {
    const exited = new Promise((done) => child.once("exit", done));
    child.kill();
    await exited;
  }
  children.delete(child);
}

const store = path.join(WORK, "notes");
const profile = path.join(WORK, "chrome");
mkdirSync(store, { recursive: true });
mkdirSync(profile, { recursive: true });
const port = await freePort();
const base = `http://127.0.0.1:${port}`;
const startService = () => start(process.execPath, [SERVICE, store, PAGE], { NOTES_ADDRESS: `127.0.0.1:${port}` });
const serviceIsUp = () => fetch(`${base}/api/notes/stats`).then((response) => response.ok);

// One tab, with the problems of its console and the requests that it sent.
async function openTab(devtools, name) {
  const target = await (await fetch(`${devtools}/json/new?about:blank`, { method: "PUT" })).json();
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, fail) => {
    socket.onopen = done;
    socket.onerror = fail;
  });
  let last = 0;
  const waiting = new Map();
  const tab = { name, problems: [], requests: [], held: [] };
  socket.onmessage = (event) => {
    const message = JSON.parse(event.data);
    if (waiting.has(message.id)) {
      const [done, fail] = waiting.get(message.id);
      waiting.delete(message.id);
      if (message.error) fail(new Error(JSON.stringify(message.error)));
      else done(message.result);
    } else if (message.method === "Runtime.consoleAPICalled" && ["error", "assert"].includes(message.params.type)) {
      tab.problems.push(`console: ${message.params.args.map((arg) => arg.value ?? arg.description).join(" ")}`);
    } else if (message.method === "Runtime.exceptionThrown") {
      tab.problems.push(`exception: ${message.params.exceptionDetails.exception?.description}`);
    } else if (message.method === "Log.entryAdded" && message.params.entry.level === "error") {
      tab.problems.push(`log: ${message.params.entry.text} ${message.params.entry.url ?? ""}`);
    } else if (message.method === "Page.javascriptDialogOpening") {
      tab.problems.push(`dialog: ${message.params.message}`);
    } else if (message.method === "Fetch.requestPaused") {
      tab.held.push(message.params.requestId);
    } else if (message.method === "Network.requestWillBeSent") {
      const { method, url } = message.params.request;
      tab.requests.push(`${method} ${url.slice(base.length)}`);
    }
  };
  const send = (method, params = {}) =>
    new Promise((done, fail) => {
      last += 1;
      waiting.set(last, [done, fail]);
      socket.send(JSON.stringify({ id: last, method, params }));
    });
  for (const domain of ["Runtime", "Log", "Page", "Network"]) await send(`${domain}.enable`);
  // Runs `code` in the page with the helpers `h`, and gives its value.
  tab.run = async (code) => {
    const expression = `(() => { const h = ${HELPERS}; ${code} })()`;
    const result = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description);
    return result.result.value;
  };
  tab.load = async () => {
    await send("Page.navigate", { url: `${base}/` });
    await until(() => tab.run(`return document.querySelector("button")?.onclick != null`), `the script of ${name}`);
  };
  tab.titles = () => tab.run(`return h.rows().map((row) => row.querySelector("h2")?.textContent)`);
  tab.text = () => tab.run(`return document.body.innerText`);
  tab.type = (scope, label, value) => tab.run(`h.type(h.field(${scope}, ${JSON.stringify(label)}), ${JSON.stringify(value)}); return 1`);
  tab.click = (scope, label) => tab.run(`h.button(${scope}, ${JSON.stringify(label)}).click(); return 1`);
  tab.send = send;
  tab.close = () => socket.close();
  return tab;
}

// Finding things in the page as a person does: by the text of a label or a button.
const HELPERS = `{
  label: (scope, text) => [...scope.querySelectorAll("label")].find((l) => l.textContent.trim().startsWith(text)),
  field: (scope, text) => h.label(scope, text).querySelector("input,textarea"),
  type: (field, value) => {
    const kind = field.tagName === "TEXTAREA" ? HTMLTextAreaElement : HTMLInputElement;
    Object.getOwnPropertyDescriptor(kind.prototype, "value").set.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  },
  button: (scope, text) => [...scope.querySelectorAll("button")].find((b) => b.textContent.trim() === text),
  form: () => [...document.querySelectorAll("section")].find((s) => s.querySelector("h2")?.textContent === "New note"),
  after: (text) => {
    const next = h.label(h.form(), text)?.nextElementSibling;
    return next?.classList.contains("error") ? next.textContent : null;
  },
  rows: () => [...document.querySelectorAll("li")],
  row: (title) => h.rows().find((r) => r.querySelector("h2")?.textContent === title),
}`;
const FORM = "h.form()";
const row = (title) => `h.row(${JSON.stringify(title)})`;
const same = (left, right) => JSON.stringify(left) === JSON.stringify(right);

async function main() {
  let service = startService();
  const chrome = start(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--disable-gpu", "about:blank"]);
  await until(serviceIsUp, "the service");
  // Chrome writes the port that it chose into the profile.
  const devtools = await until(() => `http://127.0.0.1:${readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n")[0]}`, "the port of Chrome");
  await until(() => fetch(`${devtools}/json/version`).then((response) => response.ok), "Chrome");
  step(`the service at ${base} (pid ${service.pid}), Chrome at ${devtools} (pid ${chrome.pid})`);
  const a = await openTab(devtools, "A");
  const b = await openTab(devtools, "B");
  await a.load();
  await b.load();
  await until(async () => (await a.text()).includes("No notes yet.") && (await b.text()).includes("No notes yet."), "two empty lists");
  // A mark that loading the page again would lose.
  await b.run(`window.kept = true; return 1`);
  check(a.requests.some((request) => request.startsWith("GET /api/notes/list?query=")), `A loads the list with GET: ${a.requests}`);
  step("load: both tabs show the empty list, which A loaded with GET");

  await a.type(FORM, "Title", "  ");
  await a.type(FORM, "Text", "a".repeat(2001));
  await a.click(FORM, "Add");
  const errors = await until(() => a.run(`const t = h.after("Title"), x = h.after("Text"); return t && x && [t, x]`), "two reasons", 2000);
  check(same(errors, ["a note needs a title", "a text has at most 2,000 characters"]), `the reasons: ${errors}`);
  check(!a.requests.some((request) => request.includes("/api/notes/add")), "the wrong form sent nothing");
  step("a form with two wrong fields shows each reason beside its field, and sends nothing");

  await a.type(FORM, "Title", "Tea");
  await a.type(FORM, "Text", "green");
  await a.click(FORM, "Add");
  await until(async () => same(await a.titles(), ["Tea"]), "Tea in A");
  await until(async () => same(await b.titles(), ["Tea"]), "Tea in B", 2000);
  check(await b.run(`return window.kept === true`), "B was not loaded again");
  step("add: A adds Tea, and B shows it without loading again");
  for (const [title, text] of [["Coffee", "dark"], ["Green tea", "sencha"]]) {
    await a.type(FORM, "Title", title);
    await a.type(FORM, "Text", text);
    await a.click(FORM, "Add");
    await until(async () => (await a.titles()).includes(title), `${title} in A`);
  }

  await b.run(`h.type(document.querySelector("input.search"), "tea"); return 1`);
  await until(async () => same(await b.titles(), ["Green tea", "Tea"]), "the search in B");
  await b.run(`h.type(document.querySelector("input.search"), ""); return 1`);
  await until(async () => (await b.titles()).length === 3, "the whole list in B");
  step("search: B finds the two notes with tea");

  await a.click(row("Coffee"), "Edit");
  await until(() => a.run(`return h.button(${row("Coffee")}, "Save") != null`), "the edit form");
  await a.type(row("Coffee"), "Title", "Black coffee");
  await a.click(row("Coffee"), "Save");
  await until(async () => (await b.titles()).includes("Black coffee"), "the change in B", 2000);
  step("change: A renames Coffee, and B shows the new title");

  await b.click(row("Tea"), "Delete");
  await b.click(row("Tea"), "Yes, delete");
  await until(async () => same(await a.titles(), ["Green tea", "Black coffee"]), "Tea gone from A", 2000);
  step("delete: B deletes Tea, and A no longer shows it");

  await stop(service);
  await until(async () => (await a.text()).includes("cannot be reached") && (await b.text()).includes("cannot be reached"), "both tabs say that the service is gone", 5000);
  step("the service stops: both tabs say that it cannot be reached");
  service = startService();
  await until(serviceIsUp, "the service again");
  await fetch(`${base}/api/notes/add`, { method: "POST", body: JSON.stringify({ input: { title: "After", text: "" } }) });
  for (const tab of [a, b]) {
    await until(async () => (await tab.titles()).includes("After") && !(await tab.text()).includes("cannot be reached"), `${tab.name} listens again`, 6000);
  }
  step("the service starts again: both tabs listen again and show a note added meanwhile");

  await firstPage(devtools, a);

  const log = service.out.split("\n");
  check(log.some((line) => /^GET \/api\/notes\/list 200 \d+ms list request [0-9a-f]{16}$/.test(line)), `the log names the call and its request-id:\n${service.out}`);
  step(`the log of the service: ${log.find((line) => line.startsWith("GET /api/notes/list"))}`);
  // A stopped service gives these on purpose: the stream breaks, and listening again is refused.
  const expected = [/ERR_CONNECTION_REFUSED/, /ERR_INCOMPLETE_CHUNKED_ENCODING/, /ERR_EMPTY_RESPONSE/];
  for (const tab of [a, b, c]) {
    const unexpected = tab.problems.filter((problem) => !expected.some((pattern) => pattern.test(problem)));
    check(unexpected.length === 0, `the console of ${tab.name}: ${unexpected.join("\n")}`);
  }
  step(`the consoles have no other errors (A ${a.problems.length} and B ${b.problems.length} from the stop)`);
  a.close();
  b.close();
  c.close();
}

const EVIL = "</script><script>alert(1)</script>";
let c;

// The first page comes from the service with the notes in it. A third tab holds the script of the
// page back, to see the page before the script runs and what the script then does with it.
async function firstPage(devtools, a) {
  await fetch(`${base}/api/notes/add`, { method: "POST", body: JSON.stringify({ input: { title: EVIL, text: "<!--" } }) });
  const response = await fetch(`${base}/`);
  const raw = await response.text();
  const main = raw.slice(raw.indexOf('<main id="app">'), raw.indexOf("</main>"));
  check(["Green tea", "Black coffee", "After"].every((title) => main.includes(`<h2>${title}</h2>`)), `the notes are in the HTML: ${main}`);
  check(main.includes("&lt;/script&gt;&lt;script&gt;alert(1)&lt;/script&gt;") && !raw.includes(EVIL) && !raw.includes("<!--"), `the HTML escapes the title: ${raw}`);
  check(raw.split("<script").length === 3, "the page has two script elements: the program, and the answers");
  check(response.headers.get("cache-control") === "no-store", "no cache keeps the first page");
  step("first page: GET / has the notes as HTML, escaped, and no cache keeps it");

  c = await openTab(devtools, "C");
  await c.send("Fetch.enable", { patterns: [{ urlPattern: "*/dist/main.js" }] });
  await c.send("Page.navigate", { url: `${base}/` });
  await until(() => c.held.length > 0, "the script held back");
  await until(async () => (await c.titles()).length === 4, "the notes before the script");
  const before = await c.run(`const all = [...document.querySelectorAll("#app *")];
    all.forEach((node) => (node.seen = true));
    h.field(h.form(), "Title").focus();
    h.field(h.form(), "Title").value = "typed early";
    return all.length`);
  await fetch(`${base}/api/notes/add`, { method: "POST", body: JSON.stringify({ input: { title: "Between", text: "" } }) });
  await c.send("Fetch.continueRequest", { requestId: c.held[0] });
  await until(async () => (await c.titles()).includes("Between"), "the note added before the stream opened");
  const after = await c.run(`const field = h.field(h.form(), "Title");
    return { kept: [...document.querySelectorAll("#app *")].filter((node) => node.seen).length, value: field.value, focused: document.activeElement === field }`);
  check(after.kept === before && after.value === "typed early" && after.focused, `the script takes over the elements: ${before} ${JSON.stringify(after)}`);
  const opened = c.requests.findIndex((request) => request.includes("/api/notes/changes"));
  const first = c.requests.slice(0, opened);
  check(opened > 0 && !first.some((request) => /\/api\/notes\/(list|stats)/.test(request)), `no list or stats before the stream: ${c.requests}`);
  step(`take over: all ${before} elements, the typed title, and the focus stay; no list or stats before the stream; a note added meanwhile shows`);

  await a.type(FORM, "Title", "From A");
  await a.click(FORM, "Add");
  await until(async () => (await c.titles()).includes("From A"), "the note of A in C", 2000);
  step("a note added in another tab appears in the tab that started from the first page");
}

try {
  await main();
  // A test that takes longer waits too long somewhere, or the machine is too busy to say.
  check(Date.now() - started < 15000, "the steps take less than 15 seconds");
  step("all steps passed");
} catch (error) {
  console.log(`FAILED: ${error.stack ?? error}`);
  process.exitCode = 1;
} finally {
  stopAll();
}
