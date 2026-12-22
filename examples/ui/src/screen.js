// The address of the page for `ui/screen`: reading it, changing it without loading the page again,
// and hearing the browser's buttons for back and forward.
import { post } from "./page.js";
export { focus_on } from "./page.js";

export const address = () => globalThis.location.pathname + globalThis.location.search;

export const push_address = (address) => globalThis.history.pushState(null, "", address);

export const replace_address = (address) => globalThis.history.replaceState(null, "", address);

// What the browser keeps for this server, or null if a person or a setting forbids it.
const storage = () => {
  try {
    return globalThis.localStorage;
  } catch {
    return null;
  }
};

export const stored = () => Object.entries(storage() ?? {});

export const store = (name, text) => {
  try {
    if (text === null) storage()?.removeItem(name);
    else storage()?.setItem(name, text);
  } catch (error) {
    // The storage is full. The page still has the value.
    console.warn(`the browser does not keep \`${name}\`: ${error.message}`);
  }
};

export const on_stored = (kept) => {
  globalThis.addEventListener("storage", (event) => {
    if (event.key !== null && event.storageArea === storage()) post(kept(event.key, event.newValue));
  });
};

// A click on a link of `component.link` is handled by the page, which goes to the address without
// loading again. A click with a key held, or with another button, is left to the browser, which
// may open the address in another tab, as it does for every link.
const isPlain = (event) =>
  event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey;

export const on_back = (back) => {
  globalThis.addEventListener("popstate", () => post(back));
  document.addEventListener("click", (event) => {
    const link = event.target instanceof Element ? event.target.closest("a[href]") : null;
    if (link === null || link.onclick === null) return;
    if (isPlain(event)) event.preventDefault();
    else event.stopPropagation();
  }, true);
};
