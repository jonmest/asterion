// Shows values of the type `Html` in the page, and gives an event when people click.

// The events of the page that `next` has not given yet.
let inbox = [];
// Resolves the promise that `next` gave, while the program waits for an event.
let wake = null;

// Whether the next `show` is the first, which takes over the elements that the server wrote.
let isFirst = true;

// Gives the element its attributes and events, and gives back the attributes that it should have.
const setAttributes = (node, html) => {
  const wanted = new Map();
  node.onclick = null;
  node.oninput = null;
  node.onchange = null;
  node.onsubmit = null;
  node.asterionKeys = new Map();
  node.asterionLeft = [];
  for (const attribute of html.attributes) {
    if (attribute.tag === "Property") wanted.set(attribute.name, attribute.value);
    else if (attribute.tag === "Flag" && attribute.is_on) wanted.set(attribute.name, "");
    else if (attribute.tag === "OnClick") {
      node.onclick = (event) => {
        // The innermost element that hears a click is the one that it is for.
        event.stopPropagation();
        post(attribute._0);
      };
    } else if (attribute.tag === "OnInput") node.oninput = () => post(attribute._0(node.value));
    else if (attribute.tag === "OnCheck") node.onchange = () => post(attribute._0(node.checked));
    else if (attribute.tag === "OnSubmit") node.onsubmit = () => post(attribute._0);
    else if (attribute.tag === "OnKey") node.asterionKeys.set(attribute.key, attribute.event);
    else if (attribute.tag === "OnLeave") node.asterionLeft.push(attribute._0);
  }
  for (const name of node.getAttributeNames()) {
    if (!wanted.has(name)) node.removeAttribute(name);
  }
  for (const [name, value] of wanted) {
    if (node.getAttribute(name) !== value) node.setAttribute(name, value);
  }
  return wanted;
};

// What a choice of the server shows before anybody chooses.
const firstChoice = (node) =>
  ([...node.options].find((option) => option.defaultSelected) ?? node.options[0])?.value;

// After a person used a field, its attributes no longer say what it shows; its properties do. What
// people typed, ticked, or chose in a field of the server before the script ran is kept, and the page
// hears it as if it had happened now. The options of a choice are there already.
const setValue = (node, wanted, adopting) => {
  if (node.type === "checkbox" || node.type === "radio") {
    const checked = wanted.has("checked");
    if (node.checked === checked) return;
    if (adopting && node.checked !== node.defaultChecked && node.onchange !== null) node.onchange();
    else node.checked = checked;
    return;
  }
  if (!wanted.has("value") || node.value === wanted.get("value")) return;
  const first = node.nodeName === "SELECT" ? firstChoice(node) : node.defaultValue;
  if (adopting && node.value !== first && node.oninput !== null) node.oninput();
  else node.value = wanted.get("value");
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
    const attributes = setAttributes(node, html);
    draw(node, html.children, adopting);
    setValue(node, attributes, adopting);
  });
  while (parent.childNodes.length > wanted.length) parent.lastChild.remove();
};

// Whether the page is being drawn, when elements that go away lose the focus.
let isDrawing = false;

const container = () => document.getElementById("app");

export const show = (view) => {
  if (isFirst) listen();
  isDrawing = true;
  draw(container(), view, isFirst);
  isDrawing = false;
  isFirst = false;
};

// The elements from `node` up to the container of the page, or none if it is outside.
const upFrom = (node) => {
  const found = [];
  const top = container();
  for (; node !== null && node !== top; node = node.parentNode) found.push(node);
  return node === null ? [] : found;
};

// The name of a key, as `keys.ast` has them. Shift is a part of the name of a letter: `k` and `K`.
const nameOfKey = (event) =>
  (event.ctrlKey ? "Control+" : "") + (event.altKey ? "Alt+" : "") +
  (event.shiftKey && [...event.key].length > 1 ? "Shift+" : "") + (event.metaKey ? "Meta+" : "") +
  event.key;

const isTyped = (node) =>
  node.nodeName === "TEXTAREA" ||
  (node.nodeName === "INPUT" && !["checkbox", "radio", "submit", "button"].includes(node.type));

const listen = () => {
  document.addEventListener("keydown", (event) => {
    if (event.isComposing) return;
    const name = nameOfKey(event);
    const around = upFrom(event.target);
    if (around.length > 0 && isTyped(event.target) && [...name].length === 1) return;
    const hearing = around.length > 0 ? around : [...container().children];
    const found = hearing.find((node) => node.asterionKeys?.has(name));
    if (found === undefined) return;
    event.preventDefault();
    post(found.asterionKeys.get(name));
  });
  document.addEventListener("focusout", (event) => {
    // The focus comes back when a person comes back to the window.
    if (isDrawing || !document.hasFocus()) return;
    for (const node of upFrom(event.target)) {
      if (!node.contains(event.relatedTarget)) for (const left of node.asterionLeft ?? []) post(left);
    }
  });
  // Only a form that says where it goes leaves the page.
  document.addEventListener("submit", (event) => {
    if (upFrom(event.target).length > 0 && !event.target.hasAttribute("action")) {
      event.preventDefault();
    }
  });
};

// The text of a label, without what is in the fields inside of it.
const words = (node) => {
  if (node.nodeType === Node.TEXT_NODE) return node.data;
  if (["SELECT", "TEXTAREA", "BUTTON"].includes(node.nodeName)) return "";
  return [...node.childNodes].map(words).join("");
};

// What people call a field or a button, the best name first, as `find.ast` does it.
const namesOf = (node) => {
  const own = node.nodeName === "BUTTON" ? node.textContent : [...(node.labels ?? [])].map(words)[0];
  const given = ["aria-label", "placeholder", "name"].map((name) => node.getAttribute(name));
  return [own, ...given].map((name) => name?.trim() ?? "");
};

// Gives `node` the focus, with the cursor after its text.
const give = (node) => {
  node.focus();
  try {
    if (isTyped(node)) node.setSelectionRange(node.value.length, node.value.length);
  } catch {
    // A field for something like a number has no cursor that can be moved.
  }
};

// Puts the focus on the field or the button `label` that is nearest to what has it now. Gives
// whether there is one.
export const focus_on = (label) => {
  const all = [...container().querySelectorAll("input, textarea, select, button")];
  const kinds = all.map((node) => namesOf(node).indexOf(label));
  const best = Math.min(...kinds.filter((kind) => kind >= 0));
  const named = all.filter((_, index) => kinds[index] === best);
  if (named.length === 0) return false;
  for (let around = document.activeElement; around !== null; around = around.parentElement) {
    const near = named.find((node) => around.contains(node));
    if (near === undefined) continue;
    give(near);
    return true;
  }
  give(named[0]);
  return true;
};

const take = () => {
  const events = inbox;
  inbox = [];
  return events;
};

// The events that are there, or a promise of the next ones.
export const next = (_view) => {
  if (inbox.length > 0) return take();
  return new Promise((resolve) => {
    wake = resolve;
  });
};

export const post = (event) => {
  inbox.push(event);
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
