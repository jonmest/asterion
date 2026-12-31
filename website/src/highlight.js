// Colors for Asterion code. The build and the page both use it.

const KEYWORDS = new Set(
  ("as break continue defer deriving effect else fn for handle if impl import in kept let local " +
    "match mut opaque pub resume return stop test trait type while with").split(" "),
);
const TOKEN =
  /(\/\/.*)|([a-z_]*"(?:\\.|\$\{(?:[^{}"]|"[^"]*")*\}|[^"\\])*")|\b(does)\b|([A-Z]\w*)|([a-z_]\w*)(?=(\()?)|(\d[\d_.]*)|([^])/g;

export const escape = (text) =>
  text.replace(/[&<>"]/g, (sign) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[sign]);

const colored = (kind, text) => `<span class="${kind}">${escape(text)}</span>`;

// A text, in which the code of each `${...}` looks like code.
const quoted = (text) =>
  text
    .split(/(\$\{(?:[^{}"]|"[^"]*")*\})/)
    .map((part, index) => (index % 2 === 0 ? part && colored("s", part) : escape(part)))
    .join("");

/** Turns code into HTML. What stands after `does`, which is what a function can do, has a color of its own. */
export function highlight(code) {
  let row = false;
  let depth = 0;
  let html = "";
  for (const [text, comment, string, does, type, word, call, number] of code.matchAll(TOKEN)) {
    if (does) {
      row = true;
      depth = 0;
      html += colored("d", text);
      continue;
    }
    if (row && "([".includes(text)) depth += 1;
    if (row && ")]".includes(text)) depth -= 1;
    if (row && (depth < 0 || "{=\n".includes(text))) row = false;
    if (comment) html += colored("c", text);
    else if (string) html += quoted(text);
    else if (row && text.trim()) html += colored("d", text);
    else if (type || /^([iu](8|16|32|64)|f(32|64)|usize|isize)$/.test(word)) html += colored("t", text);
    else if (word && KEYWORDS.has(word)) html += colored("k", text);
    else if (call) html += colored("f", text);
    else if (number) html += colored("n", text);
    else html += escape(text);
  }
  return html;
}

const shown = (line) => {
  const html = escape(line);
  if (/^(error|failed|panic)\b/.test(line)) return `<b class="bad">${html}</b>`;
  if (/^warning\b/.test(line)) return `<b class="warn">${html}</b>`;
  if (/^\s*(\d+ )?\|\s+[-^]+/.test(line)) return `<span class="bad">${html}</span>`;
  return html;
};

/** Turns a message of the compiler, or what a program writes, into HTML with an element for each line. */
export const rows = (text) =>
  text
    .replace(/\n+$/, "")
    .split("\n")
    .map((line) => `<span class="row">${shown(line)}</span>`)
    .join("");
