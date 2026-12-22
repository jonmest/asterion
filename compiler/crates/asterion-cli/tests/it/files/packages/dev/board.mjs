// Drives the page of `examples/projects_board` in headless Chrome over the DevTools protocol, while
// `asterion dev` runs: somebody makes an account and adds a project, and sees what another person,
// played by this script with `fetch`, does to the board. `board.rs` runs it with these variables:
//   BASE     the address of `asterion dev`
//   CHROME   the browser
//   PROFILE  an empty folder for the profile of the browser
import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";

const { BASE, CHROME, PROFILE } = process.env;
const chrome = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${PROFILE}`, "--no-first-run", "--disable-gpu", "about:blank"], { stdio: "ignore" });
process.on("exit", () => chrome.kill("SIGKILL"));

// Waits until `test` gives something true, or fails after ten seconds.
async function until(test, what) {
  const end = Date.now() + 10_000;
  for (;;) {
    const value = await Promise.resolve().then(test).catch(() => null);
    if (value) return value;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await new Promise((done) => setTimeout(done, 25));
  }
}

const port = await until(() => readFileSync(path.join(PROFILE, "DevToolsActivePort"), "utf8").split("\n")[0], "the port of Chrome");
const target = await (await fetch(`http://127.0.0.1:${port}/json/new?${BASE}/`, { method: "PUT" })).json();
const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((done, fail) => Object.assign(socket, { onopen: done, onerror: fail }));
const waiting = new Map();
socket.onmessage = ({ data }) => {
  const { id, result } = JSON.parse(data);
  waiting.get(id)?.(result);
};
const run = (code) =>
  new Promise((done, fail) => {
    const id = waiting.size + 1;
    waiting.set(id, ({ result, exceptionDetails }) => (exceptionDetails ? fail(new Error(exceptionDetails.exception?.description)) : done(result.value)));
    socket.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression: `(() => { ${code} })()`, returnByValue: true } }));
  });
const shows = (text) => until(() => run(`return document.body.innerText.includes(${JSON.stringify(text)})`), `the text ${text}`);
const type = (name, text) =>
  run(`const field = document.querySelector("input[name=${name}]");
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(field, ${JSON.stringify(text)});
    field.dispatchEvent(new Event("input", { bubbles: true }))`);
const click = (label) =>
  run(`[...document.querySelectorAll("button")].find((button) => button.textContent === ${JSON.stringify(label)}).click()`);

const call = async (name, body, cookie = "") => {
  const answer = await fetch(`${BASE}/api/board/${name}`, { method: "POST", body: JSON.stringify(body), headers: { cookie } });
  if (!answer.ok) throw new Error(`${name}: ${answer.status} ${await answer.text()}`);
  return answer;
};

try {
  await shows("Make an account");
  await type("name", "Ada");
  await type("password", "correct horse");
  await click("Make an account");
  await shows("Signed in as Ada");
  await shows("No projects yet.");
  await type("title", "Tea");
  await click("Add");
  await shows("Ada, planned");
  console.log("Ada made an account and added Tea");

  // Loading the page again would lose the mark.
  await run("window.mark = 1");
  const bo = (await call("sign_up", { name: "Bo", password: "battery staple" })).headers.get("set-cookie").split(";")[0];
  await call("move_to", { id: 1, stage: { type: "Active" } }, bo);
  await shows("Ada, active");
  await call("add", { title: "Cake" }, bo);
  await shows("Bo, planned");
  if ((await run("return window.mark")) !== 1) throw new Error("the page was loaded again");
  console.log("Ada saw what Bo did");

  // The browser keeps the cookie.
  await run("location.reload()");
  await until(async () => (await run("return window.mark")) !== 1, "the page again");
  await shows("Signed in as Ada");
  await click("Sign out");
  await shows("Make an account");
  console.log("all steps passed");
} catch (error) {
  console.log(`FAILED: ${error.stack}`);
  console.log(await run("return document.body.innerText").catch(() => "no page"));
  process.exitCode = 1;
}
socket.close();
chrome.kill("SIGKILL");
