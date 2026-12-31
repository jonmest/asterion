// Makes the code of the tour something to change and run. Without this script, the page still shows all
// of the code and what it writes.

import { highlight, rows } from "./highlight.js";

const calm = matchMedia("(prefers-reduced-motion: reduce)");
const EASE = "cubic-bezier(0.2, 0, 0, 1)";

// ---- The compiler, which is loaded when somebody first touches a program ----

let engine;
let isLoaded = false;
let last = 0;
const waiting = new Map();
const start = () => {
  if (engine) return;
  engine = new Worker("engine.js");
  const all = (answer) => {
    for (const done of waiting.values()) done(answer);
    waiting.clear();
  };
  engine.onmessage = ({ data }) => {
    isLoaded = true;
    waiting.get(data.id)?.(data);
    waiting.delete(data.id);
  };
  engine.onerror = () => {
    engine = undefined;
    all({ problem: "it did not start" });
  };
};
const compile = (files, tests) => {
  start();
  const id = ++last;
  return new Promise((done) => {
    waiting.set(id, done);
    engine.postMessage({ id, files, tests });
  });
};

// ---- Running what it gives ----

// Tells the page each line, that the code was loaded (`null`), and that no timer is left (`true`), which
// is when a program that waits has ended.
const PRELUDE = `{
  const tell = (...parts) => postMessage(parts.filter((part) => part !== "%s").join(" "));
  console.log = tell; console.error = tell; console.warn = tell;
  const { setTimeout: later, clearTimeout: never } = globalThis;
  const open = new Set();
  let isLoaded = false;
  const look = () => later(() => { if (isLoaded && open.size === 0) postMessage(true); }, 0);
  globalThis.setTimeout = (run, time, ...values) => {
    const timer = later(() => { open.delete(timer); try { run(...values); } finally { look(); } }, time);
    open.add(timer);
    return timer;
  };
  globalThis.clearTimeout = (timer) => { open.delete(timer); never(timer); look(); };
  globalThis.loaded = () => { isLoaded = true; postMessage(null); look(); };
}\n`;
const LIMIT = 4000;

/** Runs JavaScript in a thread of its own. `write` gets each line, and `ended` is called once. Gives the
 * function that stops it. */
function run(code, write, ended) {
  const address = URL.createObjectURL(new Blob([PRELUDE, code, "\nglobalThis.loaded();"], { type: "text/javascript" }));
  const worker = new Worker(address, { type: "module" });
  const stop = () => {
    clearTimeout(limit);
    worker.terminate();
    URL.revokeObjectURL(address);
  };
  const end = () => {
    stop();
    ended();
  };
  const limit = setTimeout(() => {
    write("The program was stopped after four seconds.");
    end();
  }, LIMIT);
  worker.onmessage = ({ data }) => {
    if (data === null) clearTimeout(limit);
    else if (data === true) end();
    else write(data);
  };
  worker.onerror = (event) => {
    event.preventDefault();
    write(`error: ${event.message}`);
    end();
  };
  return stop;
}

// ---- Motion ----

/** Makes a change to the page, and lets `element` grow or shrink to its new height. */
function resize(element, change) {
  const before = element.offsetHeight;
  for (const motion of element.getAnimations()) motion.cancel();
  change();
  const after = element.offsetHeight;
  if (calm.matches || before === after) return;
  element.animate(
    [{ height: `${before}px`, overflow: "hidden" }, { height: `${after}px`, overflow: "hidden" }],
    { duration: 260, easing: EASE },
  );
}

/** The lines of `after` that `before` does not have, or the line where some were taken out. */
function changed(before, after) {
  const [old, now] = [before.split("\n"), after.split("\n")];
  let top = 0;
  while (top < now.length && top < old.length && old[top] === now[top]) top++;
  let end = 0;
  while (end < now.length - top && end < old.length - top && old.at(-1 - end) === now.at(-1 - end)) end++;
  const count = Math.max(1, now.length - top - end);
  return Array.from({ length: count }, (_, index) => Math.min(top + index, now.length - 1));
}

const bar = (line, kind) => {
  const element = document.createElement("i");
  element.className = kind;
  element.style.setProperty("--mark", line);
  return element;
};

// ---- One program of the tour ----

/** One file of a program, which can be changed. `changed` is called after each change by hand. */
function sheet(element, about, onInput, onRun) {
  const view = element.querySelector("code");
  const original = view.textContent.trimEnd();
  const marks = element.querySelector(".marks");
  const flashes = element.querySelector(".flashes");
  let wrong = [];

  const editor = document.createElement("textarea");
  Object.assign(editor, { value: original, spellcheck: false, autocomplete: "off", id: `code-${about}-${element.dataset.file}` });
  editor.setAttribute("autocapitalize", "off");
  editor.setAttribute("aria-label", `${element.dataset.file}, which you can change`);
  view.parentElement.append(editor);

  const mark = (lines, kind) => {
    for (const old of marks.querySelectorAll("i:not(.leaving)")) {
      old.classList.add("leaving");
      setTimeout(() => old.remove(), 180);
    }
    marks.append(...lines.map((line) => bar(line, kind)));
  };
  const draw = () => {
    view.innerHTML = highlight(editor.value) + "\n";
  };

  editor.addEventListener("input", () => {
    draw();
    wrong = [];
    mark([], "");
    flashes.replaceChildren();
    onInput();
  });
  editor.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.isComposing) return;
    event.preventDefault();
    if (event.ctrlKey || event.metaKey) return void onRun();
    const before = editor.value.slice(0, editor.selectionStart);
    const indent = /[^\n]*$/.exec(before)[0].match(/^ */)[0] + (/[{(\[]$/.test(before) ? "  " : "");
    // This way the browser can still take it back.
    document.execCommand("insertText", false, "\n" + indent);
  });
  editor.addEventListener("focus", start, { once: true });

  return {
    name: element.dataset.file,
    original,
    text: () => editor.value,
    set(next) {
      if (editor.value === next) return;
      const lines = changed(editor.value, next);
      resize(element, () => {
        editor.value = next;
        draw();
      });
      flashes.replaceChildren(...lines.map((line) => bar(line, "flash")));
    },
    fail(lines) {
      wrong = lines;
      mark(wrong, "wrong");
    },
    light(wanted) {
      const lines = editor.value.split("\n");
      mark(lines.flatMap((line, index) => (wanted.some((text) => line.includes(text)) ? [index] : [])), "lit");
    },
    dim: () => mark(wrong, "wrong"),
  };
}

function program(chapter) {
  const box = chapter.querySelector(".output");
  const output = box.querySelector("pre");
  const status = chapter.querySelector(".status");
  const tests = chapter.dataset.tests !== undefined;
  let stop = () => {};
  let turn = 0;
  let timer;

  const later = () => {
    press(undefined);
    clearTimeout(timer);
    timer = setTimeout(show, 450);
  };
  const sheets = [...chapter.querySelectorAll(".code")].map((element) => sheet(element, chapter.id, later, () => show()));
  // Files that the page does not show, as what connects two programs.
  const hidden = [...chapter.querySelectorAll("script[data-file]")].map((file) => [file.dataset.file, file.textContent]);
  const say = (text) => {
    if (status.textContent === text) return;
    resize(status, () => (status.textContent = text));
    if (!calm.matches) status.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 200 });
  };
  const show = async () => {
    clearTimeout(timer);
    const mine = ++turn;
    stop();
    chapter.classList.add("is-busy");
    const slow = setTimeout(() => say(isLoaded ? "Compiling" : "Loading the compiler"), 250);
    const answer = await compile(Object.fromEntries([...hidden, ...sheets.map((file) => [file.name, file.text()])]), tests);
    clearTimeout(slow);
    if (mine !== turn) return;
    if (answer.problem) {
      chapter.classList.remove("is-busy");
      say("The compiler could not run in this browser.");
      return;
    }

    const errors = answer.messages.filter((message) => message.is_error);
    const places = errors.map((message) => message.details.location).filter(Boolean);
    for (const file of sheets) file.fail(places.filter((place) => place.path === file.name).map((place) => place.line - 1));
    const messages = answer.messages.map((message) => message.text.trimEnd()).join("\n\n");
    const time = `${Math.max(1, Math.round(answer.time))} ms`;

    // What was there stays until there is something new, so that the page does not jump.
    let isNew = false;
    let lines = messages ? [...messages.split("\n"), ...(answer.code ? [""] : [])] : [];
    let rest = 500;
    let frame;
    const flush = () => {
      cancelAnimationFrame(frame);
      frame = undefined;
      if (isNew && lines.length === 0) return;
      const next = lines;
      lines = [];
      resize(box, () => {
        if (!isNew) output.replaceChildren();
        isNew = true;
        output.classList.remove("is-old");
        const from = output.childElementCount;
        output.insertAdjacentHTML("beforeend", next.length > 0 ? rows(next.join("\n") + "\n") : "");
        [...output.children].slice(from).forEach((row, index) => {
          row.classList.add("is-new");
          row.style.setProperty("--wait", `${Math.min(index * 22, 260)}ms`);
        });
      });
    };

    if (!answer.code) {
      if (errors.length === 0) lines.push("There is no `main` to run.");
      flush();
      chapter.classList.remove("is-busy");
      say(`Rejected by the compiler in ${time}`);
      return;
    }

    // Most programs are over before anybody could read this.
    const long = setTimeout(() => {
      if (mine !== turn) return;
      say("Running");
      if (!isNew) output.classList.add("is-old");
    }, 150);
    const began = performance.now();
    stop = run(
      answer.code,
      (text) => {
        if (mine !== turn || rest <= 0) return;
        const some = text.split("\n").slice(0, rest);
        rest -= some.length;
        lines.push(...some);
        frame ??= requestAnimationFrame(flush);
      },
      () => {
        clearTimeout(long);
        if (mine !== turn) return;
        flush();
        chapter.classList.remove("is-busy");
        const ran = performance.now() - began;
        say(`Compiled in ${time}, ran in ${ran < 1000 ? `${Math.max(1, Math.round(ran))} ms` : `${(ran / 1000).toFixed(1)} s`}`);
      },
    );
  };

  const tries = [...chapter.querySelectorAll(".tries button")];
  const press = (pressed) => tries.forEach((button) => button.setAttribute("aria-pressed", String(button === pressed)));
  const reset = () => sheets.forEach((file) => file.set(file.original));

  for (const button of tries) {
    button.addEventListener("click", () => {
      const isPressed = button.getAttribute("aria-pressed") === "true";
      press(isPressed ? undefined : button);
      const { from, to } = button.dataset;
      for (const file of sheets) file.set(isPressed ? file.original : file.original.replace(from, () => to));
      show();
    });
  }
  chapter.querySelector(".run").addEventListener("click", show);
  chapter.querySelector(".reset").addEventListener("click", () => {
    press(undefined);
    reset();
    show();
  });
  for (const phrase of chapter.querySelectorAll("[data-find]")) {
    phrase.tabIndex = 0;
    const wanted = phrase.dataset.find.split("|").filter(Boolean);
    // A phrase that starts with `|` means the sign itself, as in a variant.
    if (phrase.dataset.find.startsWith("|")) wanted.splice(0, wanted.length, phrase.dataset.find);
    const light = () => sheets.forEach((file) => file.light(wanted));
    const dim = () => sheets.forEach((file) => file.dim());
    phrase.addEventListener("pointerenter", light);
    phrase.addEventListener("focus", light);
    phrase.addEventListener("pointerleave", dim);
    phrase.addEventListener("blur", dim);
  }
}

// ---- The notes about the first program ----

function annotate(element) {
  const numbers = [...element.querySelectorAll(".number")];
  const notes = [...element.querySelectorAll(".notes li")];
  const titles = notes.map((note) => note.querySelector("button"));
  const marks = element.querySelector(".marks");
  const open = (chosen) => {
    for (const buttons of [numbers, titles]) {
      buttons.forEach((button, index) => button.setAttribute("aria-expanded", index === chosen));
    }
    notes.forEach((note, index) => note.classList.toggle("is-open", index === chosen));
    marks.replaceChildren(...numbers[chosen].dataset.lines.split(" ").map((line) => bar(line, "lit")));
  };
  for (const buttons of [numbers, titles]) {
    buttons.forEach((button, index) =>
      button.addEventListener("click", () => {
        open(index);
        // On a small screen the note is below the code, and perhaps outside of the window.
        notes[index].scrollIntoView({ block: "nearest", behavior: calm.matches ? "auto" : "smooth" });
      }),
    );
  }
  open(0);
}

document.querySelectorAll(".noted").forEach(annotate);
document.querySelectorAll(".chapter").forEach(program);
document.documentElement.classList.add("is-live");

// ---- Links within the page ----

// The page is long, so it fades to another place, from the side that lies on, and does not scroll there.
const canFade = () => document.startViewTransition && !calm.matches;
const fade = (isAbove, move) => {
  document.documentElement.style.setProperty("--from", isAbove ? "-1" : "1");
  return document.startViewTransition(move);
};

document.addEventListener("click", (event) => {
  const link = event.target.closest('a[href^="#"]');
  const target = link && document.getElementById(link.hash.slice(1));
  if (!target || event.defaultPrevented || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  if (!canFade()) return;
  event.preventDefault();
  fade(target.getBoundingClientRect().top < 0, () => {
    location.hash = link.hash;
    // The address may have been the same already, and then the browser stays where it is.
    target.scrollIntoView();
  });
});

// Back and forward. Firefox goes to the other place before a transition can begin, so the page remembers where
// the reader was and goes there itself. Only when the reader leaves or reloads the page, the browser does it.
const PLACES = "places";
const places = new Map(JSON.parse(sessionStorage.getItem(PLACES) ?? "[]"));
if (globalThis.navigation) {
  const leave = () => places.set(navigation.currentEntry.key, scrollY);
  navigation.addEventListener("navigate", (event) => {
    leave();
    if (event.navigationType !== "traverse" || !event.hashChange || !event.canIntercept) return;
    const { key, url } = event.destination;
    const target = document.getElementById(new URL(url).hash.slice(1));
    const to = places.get(key) ?? (target ? target.getBoundingClientRect().top + scrollY : 0);
    const move = () => scrollTo(0, to);
    // A browser that shows a movement of its own, as for a swipe, needs no second one.
    const isPlain = event.hasUAVisualTransition || !canFade();
    event.intercept({
      scroll: "manual",
      focusReset: "manual",
      handler: async () => (isPlain ? move() : fade(to < scrollY, move).updateCallbackDone),
    });
  });
  addEventListener("pageshow", () => requestAnimationFrame(() => (history.scrollRestoration = "manual")));
  addEventListener("pagehide", () => {
    leave();
    sessionStorage.setItem(PLACES, JSON.stringify([...places]));
    history.scrollRestoration = "auto";
  });
}

// ---- Commands to copy ----

for (const button of document.querySelectorAll("[data-copy]")) {
  button.hidden = false;
  button.addEventListener("click", async () => {
    await navigator.clipboard.writeText(button.closest(".commands").querySelector("code").textContent);
    button.textContent = "Copied";
    setTimeout(() => (button.textContent = "Copy"), 1600);
  });
}
