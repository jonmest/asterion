// Shows values of the type `Html` in the page, and sends messages when people click.

// The messages that people sent and that `next` has not given yet.
let inbox = [];
// Resolves the promise that `next` gave, while the program waits for a message.
let wake = null;

// Whether the next `show` is the first, which takes over the elements that the server wrote.
let isFirst = true;

const setAttributes = (node, html, adopting) => {
  const wanted = new Map();
  node.onclick = null;
  node.oninput = null;
  for (const attribute of html.attributes) {
    if (attribute.tag === "Property") wanted.set(attribute.name, attribute.value);
    else if (attribute.tag === "Flag" && attribute.is_on) wanted.set(attribute.name, "");
    else if (attribute.tag === "OnClick") node.onclick = () => post(attribute._0);
    else if (attribute.tag === "OnInput") node.oninput = () => post(attribute._0(node.value));
  }
  for (const name of node.getAttributeNames()) {
    if (!wanted.has(name)) node.removeAttribute(name);
  }
  for (const [name, value] of wanted) {
    if (node.getAttribute(name) !== value) node.setAttribute(name, value);
  }
  // After typing, the attribute `value` no longer says what a field shows; the property does.
  if (wanted.has("value") && node.value !== wanted.get("value")) {
    // Text that people typed into a field of the server before the script ran is kept, and the
    // page hears it as if it had been typed now.
    if (adopting && node.value !== node.defaultValue && node.oninput !== null) node.oninput();
    else node.value = wanted.get("value");
  }
};

const nameOf = (html) => (html.tag === "Text" ? "#text" : html.name);

// The key of an element (`page.key`), or null.
const keyOf = (html) => {
  if (html.tag === "Text") return null;
  const key = html.attributes.find((attribute) => attribute.tag === "Key");
  return key === undefined ? null : key._0;
};

// An element that the server wrote has no key: when the page takes it over, it is the one at the
// same place, as the same view wrote it.
const fits = (node, name, key, adopting) =>
  node !== undefined &&
  node.nodeName.toLowerCase() === name &&
  ((node.asterionKey ?? null) === key || (adopting && node.asterionKey === undefined));

// Puts `node` before `next`. Moving an element takes the focus from what is inside it, so the
// focus and the selected part of a field are given back.
const place = (parent, node, next) => {
  const active = document.activeElement;
  const isInside = active !== null && node.contains(active);
  const selection = isInside && "selectionStart" in active
    ? [active.selectionStart, active.selectionEnd]
    : null;
  parent.insertBefore(node, next ?? null);
  if (isInside && document.activeElement !== active) {
    active.focus();
    if (selection !== null) active.setSelectionRange(selection[0], selection[1]);
  }
};

// Makes the children of `parent` look like `wanted`. A child with a key keeps its node wherever it
// moves; one without a key keeps the node at its place if the node fits. So a field keeps the focus
// and what people typed into it. `adopting` is true for the first time, when the children are
// those that the server wrote.
const draw = (parent, wanted, adopting) => {
  const wantedKeys = new Set(wanted.map(keyOf).filter((key) => key !== null));
  const keyed = new Map();
  // The nodes of items that are gone are removed first, so that the others need not move.
  for (const node of [...parent.childNodes]) {
    if (node.asterionKey === undefined) continue;
    if (wantedKeys.has(node.asterionKey)) keyed.set(node.asterionKey, node);
    else node.remove();
  }
  wanted.forEach((html, index) => {
    const old = parent.childNodes[index];
    const name = nameOf(html);
    const key = keyOf(html);
    let node = key === null ? old : keyed.get(key) ?? (adopting ? old : undefined);
    if (!fits(node, name, key, adopting)) {
      if (key !== null && node !== undefined) node.remove();
      node = html.tag === "Text" ? document.createTextNode("") : document.createElement(name);
      if (key !== null) node.asterionKey = key;
      parent.insertBefore(node, parent.childNodes[index] ?? null);
    } else if (node !== old) {
      place(parent, node, old);
    } else if (key !== null) {
      node.asterionKey = key;
    }
    if (html.tag === "Text") {
      if (node.data !== html._0) node.data = html._0;
      return;
    }
    setAttributes(node, html, adopting);
    draw(node, html.children, adopting);
  });
  while (parent.childNodes.length > wanted.length) parent.lastChild.remove();
};

export const show = (view) => {
  draw(document.getElementById("app"), view, isFirst);
  isFirst = false;
};

const take = () => {
  const messages = inbox;
  inbox = [];
  return messages;
};

// The messages that are there, or a promise of the next ones.
export const next = (_view) => {
  if (inbox.length > 0) return take();
  return new Promise((resolve) => {
    wake = resolve;
  });
};

export const post = (message) => {
  inbox.push(message);
  if (wake !== null) {
    const resolve = wake;
    wake = null;
    resolve(take());
  }
};

export const origin = () => globalThis.location.origin;

export const search = () => globalThis.location.search;

export const text_by_id = (id) => document.getElementById(id)?.textContent ?? "";

export const random_id = () =>
  Array.from(globalThis.crypto.getRandomValues(new Uint8Array(8)), (byte) =>
    byte.toString(16).padStart(2, "0")).join("");

// The answers that the server wrote into the page for its first calls, as `ui/answers` writes
// them, or null before the first call of `take_answer`.
let firstAnswers = null;

const readAnswers = () => {
  const text = document.getElementById("ui-answers")?.textContent ?? "";
  try {
    return text === "" ? [] : JSON.parse(text);
  } catch {
    return [];
  }
};

const sameFields = (left, right) =>
  left.length === right.length &&
  left.every((field, index) => field.name === right[index].name && field.value === right[index].value);

// The answer for `request`, as an array with one response, which is used up then, or an empty
// array. It is found as `answers.take` finds it: by method, URL, headers, and body.
export const take_answer = (request) => {
  firstAnswers ??= readAnswers();
  let body;
  try {
    body = new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array(request.body));
  } catch {
    return [];
  }
  const method = request.method.tag.toUpperCase();
  const position = firstAnswers.findIndex((answered) =>
    answered.method === method &&
    answered.url === request.url &&
    answered.body === body &&
    sameFields(answered.headers, request.headers));
  if (position < 0) return [];
  const [found] = firstAnswers.splice(position, 1);
  const headers = found.answer_headers.map(({ name, value }) => ({ name, value }));
  const bytes = Array.from(new TextEncoder().encode(found.answer));
  return [{ status: Number(found.status), headers, body: bytes }];
};
