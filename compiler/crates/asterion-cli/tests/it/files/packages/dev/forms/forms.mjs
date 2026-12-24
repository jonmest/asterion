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
  is(await page.run(`return document.querySelectorAll("section li").length`), 202, "the tasks");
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
  await until(async () => (await page.focused()) === "name_of_milk", "the focus in the row");
  await page.type("!");
  // A letter in the middle leaves the cursor there.
  await page.run("document.activeElement.setSelectionRange(1, 1)");
  await page.type("a");
  await until(() => page.run(`return document.activeElement.value === "Mailk!"`), "the first letter");
  await page.type("b");
  await page.press("Escape");
  await page.shows("name: Mabilk!");
  is(await page.focused(), "Rename", "the focus after Escape");
  await page.press_button("Rename");
  await until(async () => (await page.focused()) === "name_of_milk", "the focus in the row again");
  // A row that moves keeps the focus and what was typed into it.
  await page.run(`[...document.querySelectorAll("button")].find((node) => node.textContent === "Turn").click()`);
  await until(() => page.run(`return document.activeElement.closest("li").nextSibling === null`), "the turned rows");
  is(await page.focused(), "name_of_milk", "the focus in the row that moved");
  await page.press("Tab");
  await page.press("Tab");
  await page.shows("name: Mabilk! (left)");
  const odd = () => page.run(`return document.querySelector(".odd").textContent`);
  is(await odd(), `[][#1][0:][__proto__][a/b@c]["<]`, "the odd keys");
  await page.press_button("Turn the odd");
  await until(async () => (await odd()) === `["<][a/b@c][__proto__][0:][#1][]`, "the odd keys turned around");
  await page.press("Control+k");
  await page.shows("the palette is open");
  console.log("keys and the focus were heard");

  await page.shows("stage b, done true, never false");
  is(await page.run(`return [${field("stage")}.value, ${field("done")}.checked]`), ["1", true], "the first values");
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
  is(await page.run(`return [${field("stage")}.value, ${field("done")}.checked]`), ["0", false], "the values after Reset");
  await page.focus(field("raw"));
  await page.type("k");
  await page.press("Enter");
  await page.shows("raw k");
  // A text that the page writes in another way leaves the cursor where it was.
  await page.focus(field("capitals"));
  await page.type("ade");
  await until(() => page.run(`return ${field("capitals")}.value === "ADE"`), "the capitals");
  await page.run(`${field("capitals")}.setSelectionRange(1, 1)`);
  await page.type("n");
  await until(() => page.run(`return ${field("capitals")}.value === "ANDE"`), "another capital");
  await page.type("k");
  await until(() => page.run(`return ${field("capitals")}.value === "ANKDE"`), "the cursor");
  await page.run(`const chosen = new DataTransfer();
    chosen.items.add(new File(["abc"], "a.txt")); chosen.items.add(new File(["defgh"], "b.txt"));
    const field = document.querySelector('[name="files"]'); field.files = chosen.files;
    field.dispatchEvent(new Event("change", { bubbles: true }))`);
  await page.shows("files a.txt:3:3 b.txt:5:5");
  await stays();
  console.log("the fields showed the state");

  // An address that is none, or that is code, leads nowhere, and the page goes on.
  await page.press_button("Go nowhere");
  await page.press_button("Go to code");
  await page.press_button("Code");
  await page.press_button("Half");
  await page.shows("Home");
  is(await page.run("return location.pathname + location.hash"), "/other#100%", "an address with half a sign");
  await page.run("history.back()");
  await page.shows("raw k");
  is(await page.run("return document.title"), "forms", "the title after an address that is code");
  // Whoever goes on somewhere else is not brought back.
  await page.press_button("Wait for a field");
  await new Promise((done) => setTimeout(done, 100));
  await page.focus(field("raw"));
  await page.press("Shift+Tab");
  await page.click(field("show_the_field"));
  await until(() => page.run(`return ${field("late")} !== null`), "the field that came late");
  is(await page.focused(), "show_the_field", "the focus");
  await stays();
  console.log("what a browser refuses did not end the page");

  await page.press_button("Basket");
  await page.shows("show basket");
  is(await page.run("return location.search"), "?show=basket", "the address");
  // Another page of the app begins at its top, with its title, and with the focus on its heading.
  const top = await page.run("scrollTo(0, 1500); return scrollY");
  await new Promise((done) => setTimeout(done, 100));
  await page.run(`[...document.querySelectorAll("a")].find((node) => node.textContent === "Far").click()`);
  await page.shows("Home");
  is(await page.run("return [document.title, scrollY, document.activeElement.textContent]"), ["The other", 0, "Other"], "the page that was gone to");
  await page.run("history.back()");
  await page.shows("show basket");
  // Going back, the page is as it was: its states, its place, and its title.
  await until(async () => (await page.run("return scrollY")) === top, "the place on the page");
  is(await page.run("return document.title"), "forms", "the title");
  await page.shows("raw k");
  is(await page.run("return document.activeElement.textContent"), "Forms", "the focus after going back");
  // A link to a place on the same page has a place of its own to go back from.
  const settle = () => new Promise((done) => setTimeout(done, 100));
  const before = await page.run(`[...document.querySelectorAll("a")].find((node) => node.textContent === "To the end").scrollIntoView({ block: "center" }); return scrollY`);
  await settle();
  await page.press_button("To the end");
  await until(() => page.run(`return location.hash === "#end" && scrollY > ${before}`), "the end of the page");
  await settle();
  await page.run("scrollTo(0, 700)");
  await settle();
  await page.run("history.back()");
  await until(() => page.run(`return location.hash === "" && scrollY === ${before}`), "the place before the link");
  await page.run("history.forward()");
  await until(() => page.run(`return location.hash === "#end" && scrollY === 700`), "the place after the link");
  await page.press_button("Fail");
  await page.shows("this cannot be done");
  await stays();

  await page.press_button("Ask");
  await page.shows("Really?");
  is(await page.focused(), "Yes", "the focus in the dialog");
  is(await page.run(`return document.elementFromPoint(5, 5).nodeName`), "DIALOG", "what is behind the dialog");
  await page.press("Escape");
  await until(() => page.run(`return document.querySelector("dialog") === null`), "the dialog to close");
  is(await page.focused(), "Ask", "the focus after the dialog");
  await page.press("Enter");
  await page.press_button("Yes");
  await page.shows("answer yes");
  await page.shows("time goes by");
  is(await page.run(`const { width } = document.querySelector("circle").getBoundingClientRect(); return [width > 20, document.querySelectorAll("linearGradient").length]`), [true, 1], "the picture");
  await page.run(`HTMLAnchorElement.prototype.click = function () { window.given = [this.download, this.href.slice(0, 5)]; }`);
  await page.press_button("Give");
  await until(() => page.run("return window.given"), "the file");
  is(await page.run("return window.given"), ["a.txt", "blob:"], "the file");
  await stays();
  console.log("the history, dialogs, pictures, and files worked");

  // The element that an address names is shown as soon as it is there.
  const more = await chrome.open(encodeURIComponent(`${BASE}/more#comments`));
  const isPlace = () => more.run(`return Math.abs(document.getElementById("comments").getBoundingClientRect().top) < 2`);
  await more.shows("More");
  await until(isPlace, "the element that the address names");
  await more.run("scrollTo(0, 0)");
  await more.press_button("Home");
  await more.shows("Forms");
  await more.run(`history.back()`);
  await more.shows("More");
  // A link to the address that is shown makes no entry.
  await more.press_button("Here");
  const entries = await more.run("return history.length");
  await more.press_button("Here");
  await more.press_button("Here");
  // A key is heard while the focus is on the heading, where it is after a page appeared, and while nothing has
  // it, but not when it is typed into a field of others.
  await until(async () => (await more.focused()) === "More", "the focus on the heading");
  await more.press("n");
  await more.shows("after 100");
  await more.press_button("Add");
  await more.shows("after 101");
  await more.run("document.activeElement.blur()");
  await more.press("n");
  await more.shows("after 100");
  is(await more.run("return history.length"), entries, "the entries of the history");
  // A browser puts elements of its own in place of the texts that it translates.
  const translate = () => more.run(`const walk = document.createTreeWalker(document.getElementById("app"), NodeFilter.SHOW_TEXT);
    const all = []; while (walk.nextNode()) all.push(walk.currentNode);
    for (const text of all.filter(({ parentNode }) => parentNode.nodeName !== "FONT")) {
      const font = document.createElement("font"); font.append(text.data.toUpperCase()); text.replaceWith(font); }`);
  const said = () => more.run(`return [document.getElementById("count").textContent, ...[...document.querySelectorAll("li")].map((row) => row.textContent)]`);
  await translate();
  await more.press_button("ADD");
  await until(async () => (await said())[0] === "before odd after 101", "the text after a translation");
  await translate();
  await more.press_button("ADD");
  await until(async () => (await said())[0] === "before  after 102", "the text without the element");
  await more.press_button("ROW");
  await until(async () => (await said()).length === 4, "the row after a translation");
  is((await said()).slice(1), ["row 2", "ONE", "TWO"], "the rows after a translation");
  await more.run(`const field = document.createElement("input"); field.id = "of_others"; document.body.append(field); field.focus()`);
  await more.press("n");
  is(await more.run(`return document.getElementById("of_others").value`), "n", "the field of others");
  is((await said())[0].endsWith("102"), true, "a key that was typed into a field of others");
  console.log("a translation, late parts, and keys without a focus worked");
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
    // A page without a place for the app, and without a body when the script runs.
    if (url === "/bare") return answer.setHeader("content-type", "text/html").end('<script src="/main.js"></script>');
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
  await built.shows("show basket");
  await built.press_button("Break");
  await built.shows("Something went wrong.");
  if (!(await built.run("return window.ended")).startsWith("panic: there is no element")) throw new Error("the page heard nothing");
  is(await built.focused(), "Load the page again", "the focus after a panic");
  await built.press("Enter");
  await until(() => built.run("return window.ended === undefined"), "the page again");
  await built.shows("show basket");
  const bare = await chrome.open(`http://127.0.0.1:${server.address().port}/bare`);
  await until(() => bare.run(`return document.getElementById("asterion-ended") !== null`), "the end of a page without a place for the app");
  console.log("a panic was shown");

  // A first page as a server writes it: what people do before its script runs is kept.
  await built.run(`history.replaceState(null, "", "/")`);
  await built.run("location.reload()");
  await built.shows("show all");
  first = await built.run(`return document.getElementById("app").innerHTML`);
  // A service writes what a field shows as its attributes.
  first = first.replace('name="done"', 'name="done" checked').replace('<option value="1"', '<option value="1" selected');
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
