// Opens more tabs of a page than a browser has connections to a server, and then changes the page. `tabs.rs`
// runs it with BASE, the address of `asterion dev`, SOURCE, the file of the page, CHROME, and PROFILE.
import { readFileSync, writeFileSync } from "node:fs";
import { start, until } from "../chrome.mjs";

const { BASE, SOURCE, CHROME, PROFILE } = process.env;
const chrome = await start(CHROME, PROFILE);
try {
  const tabs = [];
  for (let count = 0; count < 8; count += 1) {
    const tab = await chrome.open(`${BASE}/`);
    await tab.shows("version one");
    tabs.push(tab);
  }
  console.log("eight tabs were loaded");

  const [first] = tabs;
  const last = tabs.at(-1);
  await until(() => first.run("return document.hidden"), "the first tab to be behind the others");
  writeFileSync(SOURCE, readFileSync(SOURCE, "utf8").replace("version one", "version two"));
  await last.shows("version two");
  if (!(await first.run(`return document.body.innerText.includes("version one")`))) {
    throw new Error("a tab that nobody sees was loaded again");
  }
  await first.show_tab();
  await first.shows("version two");
  console.log("each was loaded again when somebody saw it");
} finally {
  chrome.stop();
}
process.exit(0);
