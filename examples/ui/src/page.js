// Shows values of the type `Html` in the page, and sends messages when people click.

const setAttributes = (node, html, send) => {
  const wanted = new Map();
  node.onclick = null;
  for (const attribute of html.attributes) {
    if (attribute.tag === "Property") wanted.set(attribute.name, attribute.value);
    else if (attribute.tag === "Flag" && attribute.is_on) wanted.set(attribute.name, "");
    else if (attribute.tag === "OnClick") node.onclick = () => send(attribute._0);
  }
  for (const name of node.getAttributeNames()) {
    if (!wanted.has(name)) node.removeAttribute(name);
  }
  for (const [name, value] of wanted) {
    if (node.getAttribute(name) !== value) node.setAttribute(name, value);
  }
};

// Makes the children of `parent` look like `wanted`. Nodes that fit are kept, so that a button does
// not lose the focus.
const show = (parent, wanted, send) => {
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
    setAttributes(node, html, send);
    show(node, html.children, send);
  });
  while (parent.childNodes.length > wanted.length) parent.lastChild.remove();
};

export const start = (first, update, view) => {
  const root = document.getElementById("app");
  let model = first;
  const send = (message) => {
    const [next, command] = update(model, message);
    model = next;
    draw();
    if (command.tag === "After") setTimeout(() => send(command.message()), command.time);
  };
  const draw = () => show(root, [view(model)], send);
  draw();
};
