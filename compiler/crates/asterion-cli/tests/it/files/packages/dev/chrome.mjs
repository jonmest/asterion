// Headless Chrome over the DevTools protocol, with no packages: a page, what a person does on it with
// a keyboard and a mouse, and what the page shows.
import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";

// Waits until `test` gives something true, or fails after ten seconds.
export async function until(test, what) {
  const end = Date.now() + 10_000;
  for (;;) {
    const value = await Promise.resolve().then(test).catch(() => null);
    if (value) return value;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await new Promise((done) => setTimeout(done, 25));
  }
}

const KEYS = { Enter: [13, "\r"], Escape: [27], Tab: [9], " ": [32, " "] };
const HELD = { Alt: 1, Control: 2, Meta: 4, Shift: 8 };

// Starts Chrome with an empty folder for its profile. `stop` ends it.
export async function start(program, profile) {
  const chrome = spawn(program, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--disable-gpu", "about:blank"], { stdio: "ignore" });
  process.on("exit", () => chrome.kill("SIGKILL"));
  const port = await until(() => readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n")[0], "the port of Chrome");
  const open = async (address) => {
    const target = await (await fetch(`http://127.0.0.1:${port}/json/new?${address}`, { method: "PUT" })).json();
    const socket = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((done, fail) => Object.assign(socket, { onopen: done, onerror: fail }));
    return page(socket);
  };
  return { open, stop: () => chrome.kill("SIGKILL") };
}

function page(socket) {
  const waiting = new Map();
  let count = 0;
  socket.onmessage = ({ data }) => {
    const { id, result, error } = JSON.parse(data);
    waiting.get(id)?.(result ?? { error });
    waiting.delete(id);
  };
  const send = (method, params) =>
    new Promise((done) => {
      count += 1;
      waiting.set(count, done);
      socket.send(JSON.stringify({ id: count, method, params }));
    });
  // The value of `code`, which runs in the page and gives it with `return`.
  const run = async (code) => {
    const found = await send("Runtime.evaluate", { expression: `(() => { ${code} })()`, returnByValue: true });
    if (found.exceptionDetails) throw new Error(found.exceptionDetails.exception?.description);
    return found.result.value;
  };
  const shows = (text) => until(() => run(`return document.body.innerText.includes(${JSON.stringify(text)})`), `the text ${text}`);
  // Presses a key such as `Enter` or `Control+k`, as a keyboard does.
  const press = async (name) => {
    const parts = name.split("+");
    const key = parts.pop();
    const modifiers = parts.reduce((sum, held) => sum + HELD[held], 0);
    const [code, text] = KEYS[key] ?? [key.toUpperCase().charCodeAt(0), key];
    const event = { key, modifiers, windowsVirtualKeyCode: code, text: modifiers & 7 ? undefined : text };
    await send("Input.dispatchKeyEvent", { type: "keyDown", ...event });
    await send("Input.dispatchKeyEvent", { type: "keyUp", ...event });
  };
  // Clicks in the middle of the element that `find`, an expression, gives.
  const click = async (find) => {
    const { x, y } = await until(() => run(`const node = ${find}; node.scrollIntoView({ block: "center" });
      const { x, y, width, height } = node.getBoundingClientRect(); return { x: x + width / 2, y: y + height / 2 };`), find);
    const at = { x, y, button: "left", clickCount: 1 };
    await send("Input.dispatchMouseEvent", { type: "mousePressed", ...at });
    await send("Input.dispatchMouseEvent", { type: "mouseReleased", ...at });
  };
  const button = (label) => `[...document.querySelectorAll("button, a")].find((node) => node.textContent === ${JSON.stringify(label)})`;
  return {
    run,
    shows,
    press,
    click,
    press_button: (label) => click(button(label)),
    // Types into what has the focus.
    type: (text) => send("Input.insertText", { text }),
    focus: (find) => run(`${find}.focus()`),
    // Shows what an input method has of a word that is not ready.
    compose: (text) => send("Input.imeSetComposition", { text, selectionStart: text.length, selectionEnd: text.length }),
    // Puts this tab in front of the others, which nobody sees then.
    show_tab: () => send("Page.bringToFront"),
    // The label or the text of what has the focus.
    focused: () => run(`const node = document.activeElement; return node.getAttribute("name") ?? node.textContent.slice(0, 40)`),
  };
}
