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

// Makes the children of `parent` look like `wanted`. Nodes that fit are kept, so that a button does
// not lose the focus.
const draw = (parent, wanted) => {
  wanted.forEach((html, index) => {
    const old = parent.childNodes[index];
    const name = html.tag === "Text" ? "#text" : html.name;
    let node = old;
    if (old === undefined || old.nodeName.toLowerCase() !== name) {
      node = html.tag === "Text" ? document.createTextNode("") : document.createElement(name);
      if (old === undefined) parent.append(node);
      else old.replaceWith(node);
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
  draw(document.getElementById("app"), [view]);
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
