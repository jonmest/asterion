// Builds the website into `dist`: `node website/build.mjs`.
//
// It compiles the compiler to WebAssembly, and then uses it as the page does: each program of the tour
// has to run, and each change that the tour proposes has to give what `tour.mjs` says. So the page never
// shows an output or a message that the compiler does not give.

import { execFileSync, spawnSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { chapters } from "./tour.mjs";
import { page } from "./src/page.mjs";

const here = (path) => new URL(path, import.meta.url).pathname;
const TARGET = "wasm32-unknown-unknown";

execFileSync("cargo", ["build", "--release", "--locked", "--target", TARGET, "--target-dir", here("target")], {
  cwd: here("engine"),
  stdio: "inherit",
});
const engine = here(`target/${TARGET}/release/asterion_website_engine.wasm`);
const { instance } = await WebAssembly.instantiate(readFileSync(engine), {});
const compiler = instance.exports;

function compile(files, tests) {
  const texts = Object.fromEntries(files.map((file) => [file.name, file.code]));
  const bytes = new TextEncoder().encode(JSON.stringify(texts));
  const place = compiler.room(bytes.length);
  new Uint8Array(compiler.memory.buffer, place, bytes.length).set(bytes);
  compiler.compile(tests ? 1 : 0);
  const answer = new Uint8Array(compiler.memory.buffer, compiler.answer(), compiler.answer_length());
  return JSON.parse(new TextDecoder().decode(answer));
}

/** What a program writes, with both outputs together. A test that fails is no reason to stop. */
function written(code) {
  // Two builds can run at the same time, so each has a file of its own.
  const file = here(`target/program-${process.pid}.mjs`);
  writeFileSync(file, code);
  const { NO_COLOR, ASTERION_COLORS, ...env } = process.env;
  try {
    return execFileSync("sh", ["-c", `node "${file}" 2>&1 || true`], { encoding: "utf8", env });
  } finally {
    rmSync(file);
  }
}

const problems = [];

// The command in the section about the library is native as well. The page shows what it writes.
const said = (...args) => {
  const line = args.map((arg) => (arg.includes(" ") ? `"${arg}"` : arg)).join(" ");
  const { stdout, stderr } = spawnSync(here("command/dist/shelve"), args, { encoding: "utf8" });
  return `$ shelve ${line}\n${stdout}${stderr}`.trimEnd();
};
let command = "";
try {
  execFileSync("asterion", ["build", here("command")], { encoding: "utf8", stdio: "pipe" });
  command = [said("--help"), said("--shelf=12", "Emma", "Phaedrus"), said("--shlef=12", "Emma")].join("\n\n");
  if (!command.includes("did you mean `--shelf`?")) problems.push(`command: it wrote\n${command}`);
} catch (error) {
  problems.push(`command: ${error.stderr ?? error.message}`);
}

// The service at the top of the page is a native program, which the installed `asterion` tests.
try {
  execFileSync("asterion", ["test", here("service")], { encoding: "utf8", stdio: "pipe" });
} catch (error) {
  problems.push(`service: ${error.stdout ?? ""}${error.stderr ?? error.message}`);
}
for (const chapter of chapters) {
  const { name, tests, tries } = chapter;
  // A chapter has one file, or a folder with several, of which the page hides those without a label.
  const read = (path) => readFileSync(here(`tour/${path}`), "utf8").trimEnd();
  const all = chapter.parts
    ? Object.entries(chapter.parts).map(([file, label]) => ({ name: file, label, code: read(`${name}/${file}`) }))
    : [{ name: "main.ast", label: `${name}.ast`, code: read(`${name}.ast`) }];
  chapter.files = all.filter((file) => file.label);
  chapter.hidden = all.filter((file) => !file.label);
  const answer = compile(all, tests);
  if (answer.messages.length > 0 || !answer.code) {
    problems.push(`${name}: ${answer.messages.map((message) => message.text).join("\n")}`);
    continue;
  }
  chapter.written = written(answer.code);
  for (const { label, from, to, gives } of tries) {
    const places = chapter.files.reduce((sum, file) => sum + file.code.split(from).length - 1, 0);
    if (places !== 1) problems.push(`${name}, ${label}: \`from\` is not in the code once`);
    const changed = compile(all.map((file) => ({ ...file, code: file.code.replace(from, () => to) })), tests);
    const messages = changed.messages.map((message) => message.text).join("\n");
    const isRule = /^[A-Z]+-\d+$/.test(gives);
    if (isRule === Boolean(changed.code)) problems.push(`${name}, ${label}: expected ${gives}, but got\n${messages}`);
    const found = isRule || !changed.code ? messages : `${messages}\n${written(changed.code)}`;
    if (!found.includes(gives)) problems.push(`${name}, ${label}: expected ${gives}, but got\n${found}`);
  }
}
// A link into the documents has to lead to a heading that is there.
const slug = (heading) => heading.toLowerCase().replace(/[^\w\s-]/g, "").trim().replace(/\s/g, "-");
for (const [, file, anchor] of (problems.length > 0 ? "" : page(chapters, command)).matchAll(/\/docs\/([\w-]+\.md)(?:#([\w-]+))?"/g)) {
  const headings = readFileSync(here(`../docs/${file}`), "utf8").match(/^#+ .*$/gm).map((line) => slug(line.replace(/^#+ /, "")));
  if (anchor && !headings.includes(anchor)) problems.push(`docs/${file} has no heading #${anchor}`);
}
if (problems.length > 0) {
  console.error(problems.join("\n\n"));
  process.exit(1);
}

rmSync(here("dist"), { recursive: true, force: true });
mkdirSync(here("dist/fonts"), { recursive: true });
writeFileSync(here("dist/index.html"), page(chapters, command));
for (const file of ["style.css", "tour.js", "engine.js", "highlight.js", "favicon.ico", "divider.svg"]) cpSync(here(`src/${file}`), here(`dist/${file}`));
cpSync(here("fonts"), here("dist/fonts"), { recursive: true });
cpSync(engine, here("dist/engine.wasm"));
console.log(`built ${here("dist")}`);
