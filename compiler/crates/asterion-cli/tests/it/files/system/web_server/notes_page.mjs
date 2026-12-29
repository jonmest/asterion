// Drives the notes page of `examples/notes_components` in headless Chrome over the DevTools
// protocol, with no packages: two tabs, a form with two wrong fields, add, search, change, delete,
// live updates, two clicks on Add, a search that is overtaken, the first page from the server and
// how the script takes it over, the page of one note with its own address, the back button, the
// service stopped and started again, the first page that the service writes with a title that
// tries to end its script, and a console without errors. `notes_page.rs` builds the examples and
// runs it with these variables:
//   CHROME   the browser
//   SERVICE  the executable that `asterion build` makes of `examples/notes_api`
//   PAGE     the folder of `examples/notes_components`, after `asterion build`
//   WORK     an empty folder for the notes and the profile of the browser
//   PORT, CHROME_PORT  the ports of the service and of Chrome, if they are given; otherwise a port
//            that is free and the port that Chrome chooses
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

// Whether the script of a page has taken over its elements, as an expression.
const HEARS = "document.getElementById('app').asterionNodes !== undefined";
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
const port = process.env.PORT ? Number(process.env.PORT) : await freePort();
const chromePort = process.env.CHROME_PORT ? Number(process.env.CHROME_PORT) : 0;
const base = `http://127.0.0.1:${port}`;
const startService = () => start(SERVICE, [store, PAGE], { NOTES_ADDRESS: `127.0.0.1:${port}` });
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
  const tab = { name, problems: [], requests: [], paused: [], failed: [] };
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
      tab.paused.push(message.params);
    } else if (message.method === "Network.loadingFailed") {
      tab.failed.push(message.params);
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
  tab.load = async (path = "/") => {
    await send("Page.navigate", { url: `${base}${path}` });
    await until(() => tab.run(`return ${HEARS}`), `the script of ${name} at ${path} (${tab.problems.join("; ")})`);
  };
  tab.titles = () => tab.run(`return h.rows().map((row) => row.querySelector("h2")?.textContent)`);
  tab.text = () => tab.run(`return document.body.innerText`);
  tab.type = (scope, label, value) => tab.run(`h.type(h.field(${scope}, ${JSON.stringify(label)}), ${JSON.stringify(value)}); return 1`);
  // The page is drawn a moment after an event, so a button can still be on its way.
  tab.click = (scope, label) => until(() => tab.run(`h.button(${scope}, ${JSON.stringify(label)}).click(); return 1`), `the button ${label}`);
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
    return next?.classList.contains("problem") ? next.textContent : null;
  },
  rows: () => [...document.querySelectorAll("li")],
  link: (scope, text) => [...scope.querySelectorAll("a")].find((a) => a.textContent.trim() === text),
  row: (title) => h.rows().find((r) => r.querySelector("h2")?.textContent === title),
}`;
const FORM = "h.form()";
const row = (title) => `h.row(${JSON.stringify(title)})`;
const same = (left, right) => JSON.stringify(left) === JSON.stringify(right);

async function main() {
  let service = startService();
  const chrome = start(CHROME, ["--headless=new", `--remote-debugging-port=${chromePort}`, `--user-data-dir=${profile}`, "--no-first-run", "--disable-gpu", "about:blank"]);
  await until(serviceIsUp, "the service");
  // Chrome listens on the port that it was given, or writes the port that it chose into the
  // profile.
  const devtools = chromePort ? `http://127.0.0.1:${chromePort}` : await until(() => `http://127.0.0.1:${readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n")[0]}`, "the port of Chrome", 10000);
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

  await b.run(`h.type(h.field(document, "Search"), "tea"); return 1`);
  await until(async () => same(await b.titles(), ["Green tea", "Tea"]), "the search in B");
  await b.run(`h.type(h.field(document, "Search"), ""); return 1`);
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

  // Two clicks before the page is shown again: the second one finds the code of the first one
  // running, and does nothing.
  const adds = a.requests.filter((request) => request.includes("/api/notes/add")).length;
  await a.type(FORM, "Title", "Twice");
  await a.type(FORM, "Text", "clicked");
  await a.run(`const b = h.button(h.form(), "Add"); b.click(); b.click(); return 1`);
  await until(async () => (await a.titles()).includes("Twice"), "Twice in A");
  await sleep(300);
  const twice = (await a.titles()).filter((title) => title === "Twice").length;
  const sent = a.requests.filter((request) => request.includes("/api/notes/add")).length - adds;
  check(twice === 1 && sent === 1, `one note and one call after two clicks: ${twice} notes, ${sent} calls`);
  step(`add twice quickly: ${sent} call, ${twice} note Twice, titles ${JSON.stringify(await a.titles())}`);

  // A search whose list is held on its way while another search is typed: the newer one wins.
  await a.send("Fetch.enable", { patterns: [{ urlPattern: "*query=%22tea%22*", requestStage: "Request" }] });
  await a.run(`h.type(h.field(document, "Search"), "tea"); return 1`);
  const held = await until(() => a.paused.find((paused) => paused.request.url.includes("%22tea%22")), "the held list");
  await a.run(`h.type(h.field(document, "Search"), "coffee"); return 1`);
  await until(async () => same(await a.titles(), ["Black coffee"]), "the newer search in A");
  // The page may have stopped the held request already, and then there is nothing to let through.
  const letThrough = await a.send("Fetch.continueRequest", { requestId: held.requestId }).then(() => "let through", (error) => `not let through: ${error.message}`);
  await a.send("Fetch.disable");
  await sleep(500);
  const after = await a.titles();
  check(same(after, ["Black coffee"]), `the held answer changed nothing: ${JSON.stringify(after)}`);
  const cancelled = a.failed.filter((failed) => failed.canceled).length;
  step(`search while a list is on its way: the list for "coffee" stays ${JSON.stringify(after)} while the list for "tea" was held; the held one: ${letThrough}; ${cancelled} request cancelled by the page`);
  await a.run(`h.type(h.field(document, "Search"), ""); return 1`);
  await until(async () => (await a.titles()).length === 3, "the whole list in A again");

  // The first page from the server, and how the script takes it over: the script is held while
  // the elements are marked and a title is typed into the page.
  c = await openTab(devtools, "C");
  await c.send("Fetch.enable", { patterns: [{ urlPattern: "*dist/main.js*", requestStage: "Request" }] });
  await c.send("Page.navigate", { url: `${base}/` });
  const script = await until(() => c.paused.find((paused) => paused.request.url.includes("main.js")), "the held script of C");
  // Chrome asks for the script before it has read the rest of the page.
  await until(() => c.run(`return h.rows().length > 0`), "the notes of the first page");
  const written = await c.titles();
  check(same(written, await a.titles()), `the first page has the notes: ${JSON.stringify(written)}`);
  check(await c.run(`return !(${HEARS})`), "no script ran yet in C");
  const elements = await c.run(`const all = [...document.querySelectorAll("#app *")]; for (const e of all) e.serverMark = true; return all.length`);
  await c.run(`const f = h.field(h.form(), "Title"); f.focus(); f.value = "Early"; return 1`);
  const before = c.requests.length;
  await c.send("Fetch.continueRequest", { requestId: script.requestId });
  await c.send("Fetch.disable");
  await until(() => c.run(`return ${HEARS}`), "the script of C");
  const kept = await c.run(`return [...document.querySelectorAll("#app *")].filter((e) => e.serverMark).length`);
  const focus = await c.run(`const f = h.field(h.form(), "Title"); return [f.value, document.activeElement === f]`);
  await until(() => c.requests.slice(before).some((request) => request.includes("/api/notes/changes")), "the stream of C");
  await sleep(300);
  const calls = c.requests.slice(before).filter((request) => request.includes("/api/notes/"));
  check(calls[0].includes("/api/notes/changes"), `the first call after the script is the stream: ${calls}`);
  check(kept === elements, `the elements stay: ${kept} of ${elements}`);
  check(same(focus, ["Early", true]), `the typed title stays with its focus: ${focus}`);
  step(`first page: the server wrote ${written.length} notes; the script kept ${kept} of ${elements} elements, the typed title, and its focus; its calls: ${calls.map((call) => call.split("?")[0]).join(", ")}`);
  await c.type(FORM, "Text", "typed before the script ran");
  await c.click(FORM, "Add");
  await until(async () => (await c.titles()).includes("Early"), "Early in C");
  await until(async () => (await a.titles()).includes("Early"), "Early in A", 2000);
  step("the title typed before the script ran is in the note that C adds, and A shows it");

  // A link to the page of one note, the browser's back and forward buttons, and the first page of
  // that address from the server.
  await a.run(`window.kept = "A"; return 1`);
  await a.run(`h.link(${row("Black coffee")}, "Open").click(); return 1`);
  await until(async () => (await a.text()).includes("All notes"), "the page of Black coffee in A");
  const noteUrl = await a.run(`return location.pathname`);
  check(/^\/notes\/\d+$/.test(noteUrl), `the address of the note: ${noteUrl}`);
  await until(async () => same(await a.titles(), ["Black coffee"]), "the one note Black coffee in A");
  check(await a.run(`return window.kept === "A"`), "A was not loaded again by the link");
  step(`a link: A shows ${noteUrl} with its one note, without loading the page again`);
  await a.run(`history.back(); return 1`);
  await until(async () => (await a.run(`return location.pathname`)) === "/" && (await a.titles()).length === 4, "the list in A after back");
  const listed = (await a.titles()).length;
  check(await a.run(`return window.kept === "A"`), "A was not loaded again by back");
  await a.run(`history.forward(); return 1`);
  await until(async () => (await a.run(`return location.pathname`)) === noteUrl && same(await a.titles(), ["Black coffee"]), "the note in A after forward");
  step(`back and forward: A shows / with ${listed} notes and ${noteUrl} again, without loading`);
  const whole = await (await fetch(`${base}${noteUrl}`)).text();
  const page = whole.slice(whole.indexOf("<main"), whole.indexOf("</main>"));
  check(page.includes(`<h1>Note ${noteUrl.split("/")[2]}</h1>`) && page.includes("<h2>Black coffee</h2>") && !page.includes("Green tea"), `the first page of ${noteUrl}: ${page.slice(page.indexOf("<main"), page.indexOf("<main") + 600)}`);
  await a.load(noteUrl);
  check(same(await a.titles(), ["Black coffee"]), "the loaded page of the note");
  await a.click(row("Black coffee"), "Edit");
  await a.type(row("Black coffee"), "Text", "very dark");
  await a.click(row("Black coffee"), "Save");
  await until(async () => (await b.text()).includes("very dark"), "the change from the page of the note in B", 2000);
  step(`the server writes the first page of ${noteUrl}; a note changed there reaches B`);
  await a.run(`h.link(document, "All notes").click(); return 1`);
  await until(async () => (await a.titles()).length === 4, "the list in A again");

  await stop(service);
  await until(async () => (await a.text()).includes("Live updates start again") && (await b.text()).includes("Live updates start again"), "both tabs say that they hear nothing", 5000);
  step("the service stops: both tabs say that live updates start again later");
  service = startService();
  await until(serviceIsUp, "the service again");
  await fetch(`${base}/api/notes/add`, { method: "POST", body: JSON.stringify({ input: { title: "After", text: "" } }) });
  for (const tab of [a, b]) {
    await until(async () => (await tab.titles()).includes("After") && !(await tab.text()).includes("Live updates"), `${tab.name} listens again`, 6000);
  }
  step("the service starts again: both tabs listen again and show a note added meanwhile");

  await firstPage(devtools, a);

  const log = service.out.split("\n");
  check(log.some((line) => /^GET \/api\/notes\/list 200 \d+ms list request [0-9a-f]{16}$/.test(line)), `the log names the call and its request-id:\n${service.out}`);
  step(`the log of the service: ${log.find((line) => line.startsWith("GET /api/notes/list"))}`);
  // A stopped service gives these on purpose: the stream breaks, and listening again is refused.
  // The page writes each into the console with its address, which it does not show to a person.
  const noted = /^console: .*`\/api\/notes\/changes/;
  for (const tab of [a, b]) {
    check(tab.problems.some((problem) => noted.test(problem)), `the console of ${tab.name} names the address: ${tab.problems.join("\n")}`);
    check(!(await tab.text()).includes("/api/notes"), `${tab.name} shows no address`);
  }
  const expected = [noted, /ERR_CONNECTION_REFUSED/, /ERR_INCOMPLETE_CHUNKED_ENCODING/, /ERR_EMPTY_RESPONSE/];
  for (const tab of [a, b, c, d]) {
    const unexpected = tab.problems.filter((problem) => !expected.some((pattern) => pattern.test(problem)));
    check(unexpected.length === 0, `the console of ${tab.name}: ${unexpected.join("\n")}`);
  }
  step(`the consoles have no other errors (A ${a.problems.length} and B ${b.problems.length} from the stop)`);
  for (const tab of [a, b, c, d]) tab.close();
}

const EVIL = "</script><script>alert(1)</script>";
let c;
let d;

// The first page comes from the service with the notes in it, escaped. A fourth tab holds the
// script of the page back, while a note is added before its stream opens.
async function firstPage(devtools, a) {
  await fetch(`${base}/api/notes/add`, { method: "POST", body: JSON.stringify({ input: { title: EVIL, text: "<!--" } }) });
  const response = await fetch(`${base}/`);
  const raw = await response.text();
  const main = raw.slice(raw.indexOf('<main id="app">'), raw.indexOf("</main>"));
  check(["Green tea", "Black coffee", "After", "Early", "Twice"].every((title) => main.includes(`<h2>${title}</h2>`)), `the notes are in the HTML: ${main}`);
  check(main.includes("&lt;/script&gt;&lt;script&gt;alert(1)&lt;/script&gt;") && !raw.includes(EVIL) && !raw.includes("<!--"), `the HTML escapes the title: ${raw}`);
  check(raw.split("<script").length === 3, "the page has two script elements: the program, and the answers");
  check(response.headers.get("cache-control") === "no-store", "no cache keeps the first page");
  step("first page: GET / has the notes as HTML, escaped, and no cache keeps it");

  d = await openTab(devtools, "D");
  await d.send("Fetch.enable", { patterns: [{ urlPattern: "*/dist/main.js*", requestStage: "Request" }] });
  await d.send("Page.navigate", { url: `${base}/` });
  await until(() => d.paused.length > 0, "the script held back");
  await until(async () => same(await d.titles(), await a.titles()) && (await a.titles()).includes(EVIL), "the notes before the script");
  const before = await d.run(`const all = [...document.querySelectorAll("#app *")];
    all.forEach((node) => (node.seen = true));
    h.field(h.form(), "Title").focus();
    h.field(h.form(), "Title").value = "typed early";
    return all.length`);
  await fetch(`${base}/api/notes/add`, { method: "POST", body: JSON.stringify({ input: { title: "Between", text: "" } }) });
  await d.send("Fetch.continueRequest", { requestId: d.paused[0].requestId });
  await until(async () => (await d.titles()).includes("Between"), "the note added before the stream opened");
  const after = await d.run(`const field = h.field(h.form(), "Title");
    return { kept: [...document.querySelectorAll("#app *")].filter((node) => node.seen).length, value: field.value, focused: document.activeElement === field }`);
  check(after.kept === before && after.value === "typed early" && after.focused, `the script takes over the elements: ${before} ${JSON.stringify(after)}`);
  const opened = d.requests.findIndex((request) => request.includes("/api/notes/changes"));
  const first = d.requests.slice(0, opened);
  check(opened > 0 && !first.some((request) => /\/api\/notes\/(list|stats)/.test(request)), `no list or stats before the stream: ${d.requests}`);
  step(`take over: all ${before} elements, the typed title, and the focus stay; no list or stats before the stream; a note added meanwhile shows`);

  await a.type(FORM, "Title", "From A");
  await a.click(FORM, "Add");
  await until(async () => (await d.titles()).includes("From A"), "the note of A in D", 2000);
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
