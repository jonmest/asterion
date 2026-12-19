// Shows values of the type `Html` in the page, and sends messages when people click.

// The messages that people sent and that `next` has not given yet.
let inbox = [];
// Resolves the promise that `next` gave, while the program waits for a message.
let wake = null;

const setAttributes = (node, html) => {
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
  if (wanted.has("value") && node.value !== wanted.get("value")) node.value = wanted.get("value");
};

const nameOf = (html) => (html.tag === "Text" ? "#text" : html.name);

// The key of an element (`page.key`), or null.
const keyOf = (html) => {
  if (html.tag === "Text") return null;
  const key = html.attributes.find((attribute) => attribute.tag === "Key");
  return key === undefined ? null : key._0;
};

const fits = (node, name, key) =>
  node !== undefined &&
  node.nodeName.toLowerCase() === name &&
  (node.asterionKey ?? null) === key;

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
// and what people typed into it.
const draw = (parent, wanted) => {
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
    let node = key === null ? old : keyed.get(key);
    if (!fits(node, name, key)) {
      if (key !== null && node !== undefined) node.remove();
      node = html.tag === "Text" ? document.createTextNode("") : document.createElement(name);
      if (key !== null) node.asterionKey = key;
      parent.insertBefore(node, parent.childNodes[index] ?? null);
    } else if (node !== old) {
      place(parent, node, old);
    }
    if (html.tag === "Text") {
      if (node.data !== html._0) node.data = html._0;
      return;
    }
    setAttributes(node, html);
    draw(node, html.children);
  });
  while (parent.childNodes.length > wanted.length) parent.lastChild.remove();
};

export const show = (view) => {
  draw(document.getElementById("app"), view);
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
