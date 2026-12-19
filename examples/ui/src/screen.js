// The address of the page for `ui/screen`: reading it, changing it without loading the page again,
// and hearing the browser's buttons for back and forward.
import { post } from "./page.js";

export const address = () => globalThis.location.pathname;

export const push_address = (address) => {
  if (globalThis.location.pathname !== address) globalThis.history.pushState(null, "", address);
};

// A click on a link of `component.link` is handled by the page, which goes to the address without
// loading again. A click with a key held, or with another button, is left to the browser, which
// may open the address in another tab, as it does for every link.
const isPlain = (event) =>
  event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey;

export const on_back = (message) => {
  globalThis.addEventListener("popstate", () => post(message));
  document.addEventListener("click", (event) => {
    const link = event.target instanceof Element ? event.target.closest("a[href]") : null;
    if (link === null || link.onclick === null) return;
    if (isPlain(event)) event.preventDefault();
    else event.stopPropagation();
  }, true);
};
