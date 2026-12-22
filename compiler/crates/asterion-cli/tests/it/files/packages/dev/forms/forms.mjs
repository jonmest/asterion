// Uses the page of `forms` with a keyboard and a mouse, while `asterion dev` runs. `forms.rs` runs it
// with BASE, the address of `asterion dev`, DIST, the folder that it builds, CHROME, and PROFILE, an
// empty folder.
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import path from "node:path";
import { start, until } from "../chrome.mjs";

const { BASE, DIST, CHROME, PROFILE } = process.env;
const chrome = await start(CHROME, PROFILE);
const page = await chrome.open(`${BASE}/`);
const is = (found, wanted, what) => {
  if (JSON.stringify(found) !== JSON.stringify(wanted)) throw new Error(`${what}: ${JSON.stringify(found)} is not ${JSON.stringify(wanted)}`);
};
const field = (name) => `document.querySelector('[name="${name}"]')`;
const stays = async () => is(await page.run("return window.mark"), 1, "the page was loaded again");

try {
  await page.shows("name: Milk");
  // A page that is loaded again loses the mark.
  await page.run("window.mark = 1");

  await page.focus(field("title"));
  await page.type("Tea");
  await page.press("Enter");
  // While the code waits, the button says so and is not off, and a second Enter does nothing.
  await until(() => page.run(`return document.querySelector("[type=submit]").getAttribute("aria-busy") === "true"`), "the busy button");
  await page.press("Enter");
  await page.shows("name: Tea");
  is(await page.run(`return ${field("title")}.value`), "", "the title after Enter");
  is(await page.focused(), "title", "the focus after Enter");
  is(await page.run(`return document.querySelectorAll("li").length`), 2, "the tasks");
  await stays();
  console.log("Enter sent the form once");

  await page.type("Cake");
  await page.focus(`document.querySelector("[type=submit]")`);
  await page.press(" ");
  await until(() => page.run(`return document.querySelector("[aria-busy]") !== null`), "the busy button");
  is(await page.focused(), "Add", "the focus while the button is busy");
  await page.shows("name: Cake");
  console.log("a busy button kept the focus");

  await page.press_button("Rename");
  await until(async () => (await page.focused()) === "name-of-milk", "the focus in the row");
  await page.type("!");
  // A letter in the middle leaves the cursor there.
  await page.run("document.activeElement.setSelectionRange(1, 1)");
  await page.type("a");
  await until(() => page.run(`return document.activeElement.getAttribute("value") === "Mailk!"`), "the first letter");
  await page.type("b");
  await page.press("Escape");
  await page.shows("name: Mabilk!");
  is(await page.focused(), "Rename", "the focus after Escape");
  await page.press_button("Rename");
  await until(async () => (await page.focused()) === "name-of-milk", "the focus in the row again");
  await page.press("Tab");
  await page.press("Tab");
  await page.shows("name: Mabilk! (left)");
  await page.press("Control+k");
  await page.shows("the palette is open");
  console.log("keys and the focus were heard");

  await page.shows("stage b, done true, never false");
  is(await page.run(`return [${field("stage")}.value, ${field("done")}.checked]`), ["b", true], "the first values");
  await page.click(field("never"));
  await page.click(field("done"));
  await page.shows("done false, never false");
  await until(() => page.run(`return !${field("never")}.checked`), "a box that shows the state");
  await page.click(field("done"));
  await page.shows("done true");
  await page.focus(field("stage"));
  await page.press("c");
  await page.shows("stage c");
  await page.press_button("Reset");
  await page.shows("stage a, done false");
  is(await page.run(`return [${field("stage")}.value, ${field("done")}.checked]`), ["a", false], "the values after Reset");
  await page.focus(field("raw"));
  await page.type("k");
  await page.press("Enter");
  await page.shows("raw k");
  await stays();
  console.log("the fields showed the state");

  await page.press_button("Basket");
  await page.shows("show basket");
  is(await page.run("return location.search"), "?show=basket", "the address");
  await page.press_button("Other");
  await page.shows("Home");
  await page.run("history.back()");
  await page.shows("show basket");
  await stays();
  await page.press_button("I am Ada");
  await page.shows("me Ada");
  await page.press_button("Save");
  await page.shows("message [saved]");
  is(await page.run(`return document.querySelector("[aria-busy]")`), null, "a busy button");
  await page.shows("message []");
  const second = await chrome.open(`${BASE}/?show=other`);
  await second.shows("show other, me Ada");
  await second.run(`localStorage.setItem("me", '"Bo"')`);
  await page.shows("me Bo");
  console.log("the address and the browser kept their states");
  // `asterion dev` shows the panic with its place.
  await page.press_button("Break");
  await page.shows("panic: there is no element at position 2 in an array with 1 element");
  await page.shows("src/main.ast:");
  // Without it, people read that something went wrong, and can load the page again.
  let first = "";
  let script = Promise.resolve();
  const server = createServer(async ({ url }, answer) => {
    const file = url === "/main.js" ? "main.js" : "index.html";
    if (file === "main.js") await script;
    answer.setHeader("content-type", file === "main.js" ? "text/javascript" : "text/html");
    answer.end(readFileSync(path.join(DIST, file), "utf8").replace('<main id="app">', `<main id="app">${first}`));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const built = await chrome.open(`http://127.0.0.1:${server.address().port}/`);
  await built.shows("name: Milk");
  await built.run(`addEventListener("asterion-ended", (event) => { window.ended = event.detail; })`);
  await built.press_button("Basket");
  await built.press_button("Break");
  await built.shows("Something went wrong.");
  if (!(await built.run("return window.ended")).startsWith("panic: there is no element")) throw new Error("the page heard nothing");
  is(await built.focused(), "Load the page again", "the focus after a panic");
  await built.press("Enter");
  await until(() => built.run("return window.ended === undefined"), "the page again");
  await built.shows("show basket");
  console.log("a panic was shown");

  // A first page as a server writes it: what people do before its script runs is kept.
  await built.run(`history.replaceState(null, "", "/")`);
  await built.run("location.reload()");
  await built.shows("show all");
  first = await built.run(`return document.getElementById("app").innerHTML`);
  let arrives;
  script = new Promise((done) => { arrives = done; });
  await built.run("location.reload()");
  await until(() => built.run(`return document.readyState === "interactive"`), "the page without its script");
  await built.click(field("done"));
  await built.focus(field("stage"));
  await built.press("c");
  await built.focus(field("raw"));
  await built.type("early");
  // Enter does nothing yet, and does not load the page again.
  await built.focus(field("title"));
  await built.press("Enter");
  await built.shows("stage b, done true");
  arrives();
  await built.shows("stage c, done false");
  await built.shows("raw early");
  console.log("what was done before the script ran was kept");
  console.log("all steps passed");
} catch (error) {
  console.log(`FAILED: ${error.stack}`);
  console.log(await page.run("return document.body.innerText").catch(() => "no page"));
  process.exitCode = 1;
}
chrome.stop();
process.exit();
