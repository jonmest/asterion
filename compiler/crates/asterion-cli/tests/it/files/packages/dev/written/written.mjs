// Uses a page that a service wrote, from before its script ran. `written.rs` runs it with BASE, the address of
// `asterion dev`, CHROME, and PROFILE, an empty folder.
import { start, until } from "../chrome.mjs";

const { BASE, CHROME, PROFILE } = process.env;
const chrome = await start(CHROME, PROFILE);
const page = await chrome.open(`${BASE}/`);
const is = (found, wanted, what) => {
  if (JSON.stringify(found) !== JSON.stringify(wanted)) throw new Error(`${what}: ${JSON.stringify(found)} is not ${JSON.stringify(wanted)}`);
};
const settle = (time = 350) => new Promise((done) => setTimeout(done, time));
const later = async (index) => (await page.run(`return document.getElementById("later").textContent`)).split("|")[index];
const field = (name) => `document.querySelector('[name="${name}"], [aria-label="${name}"]')`;

try {
  await page.shows("|nothing");
  await settle();
  // The script at the end of `index.html` did what a person can do before that of the page comes.
  is(await page.run(`return document.getElementById("found").textContent`), "|one|typed|false|a.txt", "what was done before the script");
  is(await page.run(`return [${field("long")}.value, ${field("size")}.value, ${field("Raw")}.value, ${field("box")}.checked]`), ["", "0", "typed", false], "the fields");
  is(await page.run(`const names = document.getElementById("names"); const picture = names.querySelector("svg");
    return [window.old === names, names.getAttribute("tabindex"), names.getAttribute("contenteditable"), picture.getAttribute("viewBox"),
      picture.firstChild.href.baseVal, names.querySelectorAll("br").length]`), [true, "0", "false", "0 0 1 1", "#x", 1], "names in capital letters");
  console.log("what a person did before the script was kept");

  is(await page.run(`return document.title`), "Two words", "the title");
  await page.run(`window.writes = 0; new MutationObserver(() => { window.writes += 1; }).observe(document.querySelector("title"), { childList: true })`);
  await page.focus(field("lines"));
  await page.run(`${field("lines")}.setSelectionRange(2, 6)`);
  await settle();
  is(await page.run(`return [${field("lines")}.selectionStart, ${field("lines")}.selectionEnd]`), [2, 6], "the selection while the page is drawn again");
  is(await page.run("return window.writes"), 0, "the writes of the same title");

  // An input method puts a word together in a field whose text the page writes in another way.
  await page.focus(field("capitals"));
  for (const text of ["n", "ni", "\u{306b}"]) {
    await page.compose(text);
    await settle(150);
  }
  await page.type("\u{4e8c}a");
  await until(() => page.run(`return ${field("capitals")}.value === "\u{4e8c}A"`), "the word of the input method");
  is(await later(1), "\u{4e8c}A", "the state of the field");
  // Safari sends the Enter that ends it after the word, with the number 229.
  await page.focus(field("Keys"));
  await page.run(`const send = (key, keyCode, isComposing) => ${field("Keys")}.dispatchEvent(new KeyboardEvent("keydown", { key, keyCode, isComposing, bubbles: true }));
    send("Enter", 229, true); send("Enter", 229, false); send("Escape", 27, false)`);
  await until(async () => (await later(2)) === "Escape ", "only the key that means something");
  console.log("the text, the selection, and the keys of an input method were left alone");

  await page.press_button("Edit b");
  await until(() => page.run(`return document.activeElement.value === "name of b"`), "the focus in the row");
  await page.press_button("Keep");
  await page.shows("|something");
  await page.run(`const other = document.createElement("iframe"); other.src = "about:blank"; document.body.append(other); other.contentWindow.localStorage.clear()`);
  await page.shows("|nothing");
  console.log("the focus went to the nearest field, and what was kept went away");

  await page.press_button("Far");
  await page.shows("\u{e4} b");
  is(await page.run("return location.pathname"), "/notes/%C3%A4%20b", "the address");
  await page.press_button("Count");
  await page.press_button("Other");
  await page.shows("other");
  await page.run("history.back()");
  await until(() => page.run(`return document.getElementById("count").textContent === "1"`), "the state after going back");
  console.log("all steps passed");
} catch (error) {
  console.log(`FAILED: ${error.stack}`);
}
chrome.stop();
process.exit();
