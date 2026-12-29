// Goes from one random page to another and compares each with the same page drawn from the start, also
// when the browser translated the one before. `drawn.rs` runs it with BASE, the address of
// `asterion dev`, CHROME, and PROFILE, an empty folder.
import { start } from "../chrome.mjs";

const { BASE, CHROME, PROFILE } = process.env;
const PAGES = 160;
const STEPS = 400;
const chrome = await start(CHROME, PROFILE);
const page = await chrome.open(`${BASE}/`);
await page.shows("ready");

const inPage = async () => {
  const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
  // What people see: names, attributes, what a field shows, and texts, of which a translation here
  // changes only the letters to capital ones.
  const seen = (node) => {
    if (node.nodeType === Node.TEXT_NODE) return node.data.toUpperCase();
    const inside = [...node.childNodes].map(seen).join("");
    if (node.nodeName === "FONT") return inside;
    const attributes = [...node.attributes].filter(({ name }) => name !== "value").map(({ name, value }) => `${name}=${value}`);
    return `<${node.namespaceURI} ${node.nodeName} ${attributes.sort()} ${node.value ?? ""}>${inside}</>`;
  };
  const translate = (tree) => {
    const walk = document.createTreeWalker(tree, NodeFilter.SHOW_TEXT);
    const texts = [];
    while (walk.nextNode()) texts.push(walk.currentNode);
    for (const text of texts.filter(({ parentNode }) => !["FONT", "OPTION"].includes(parentNode.nodeName))) {
      const font = document.createElement("font");
      font.append(text.data.toUpperCase());
      text.replaceWith(font);
    }
  };
  // Each page as it is when it begins with its number, in a frame.
  const fresh = [];
  const begin = async (seed) => {
    const frame = document.createElement("iframe");
    frame.src = `/?seed=${seed}`;
    document.body.append(frame);
    while (!frame.contentDocument?.getElementById("tree")) await sleep(5);
    fresh[seed] = seen(frame.contentDocument.getElementById("tree"));
    frame.remove();
  };
  // `asterion dev` keeps a connection for each, and a browser has six for a server.
  for (let seed = 1; seed <= PAGES; seed += 4) {
    await Promise.all(Array.from({ length: 4 }, (_, more) => begin(seed + more)));
  }
  const tree = document.getElementById("tree");
  const field = document.getElementById("seed");
  let chance = 42;
  let before = 0;
  for (let step = 0; step < STEPS; step += 1) {
    chance = (chance * 48271) % 2147483647;
    const seed = 1 + (chance % PAGES);
    if (step % 2 === 1) translate(tree);
    field.value = String(seed);
    field.dispatchEvent(new Event("input", { bubbles: true }));
    const end = Date.now() + 10_000;
    while (seen(tree) !== fresh[seed]) {
      if (Date.now() > end) return `from ${before} to ${seed}, translated: ${step % 2 === 1}\n${seen(tree)}\n${fresh[seed]}`;
      await sleep(1);
    }
    before = seed;
  }
  return `${STEPS} pages were as if drawn from the start`;
};

try {
  const code = inPage.toString().replaceAll("PAGES", PAGES).replaceAll("STEPS", STEPS);
  await page.run(`window.found = null; (${code})().catch((error) => error.stack).then((text) => { window.found = text; })`);
  let found = null;
  while (found === null) {
    await new Promise((done) => setTimeout(done, 50));
    found = await page.run("return window.found");
  }
  console.log(found);
} catch (error) {
  console.log(`FAILED: ${error.stack}`);
}
chrome.stop();
process.exit();
