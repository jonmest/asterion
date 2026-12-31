// The page, around the tour.

import { readFileSync } from "node:fs";
import { highlight, escape, rows } from "./highlight.js";

// The logo without its square, in the colour of the text.
const logo = readFileSync(new URL("logo.svg", import.meta.url), "utf8").match(/<path.*\/>/s)[0].replaceAll("#e9e3d3", "currentColor");
const SOURCE = "https://github.com/jonmest/asterion";
const docs = (file) => `${SOURCE}/blob/main/docs/${file}`;
const link = (file, text) => `<a href="${docs(file)}">${text}</a>`;

// A whole command. It is in `command/`, and the build runs it for its output.
const shelve = readFileSync(new URL("../command/src/main.ast", import.meta.url), "utf8").trimEnd();

// A whole service. It is in `service/`, where the build checks and tests it.
const service = readFileSync(new URL("../service/src/main.ast", import.meta.url), "utf8").trimEnd();

// The first two lines of its test.
const tested = readFileSync(new URL("../service/src/main_test.ast", import.meta.url), "utf8").match(/^test .*\n.*$/m)[0];

// Notes about lines of the service. `find` is a part of each line that a note is about. The number is beside
// the last one, or the one with `beside`. `more` is where a reader finds the rest.
const notes = [
  {
    title: "Effects in the signature",
    text: "The clause after <code>does</code> lists the effects of <code>loans</code>: querying a database and failing with <code>DatabaseError</code>. Leaving an effect out is a compile error. The function cannot perform other external actions, such as sending a request or reading a file, unless they appear in its type.",
    find: ["pub fn loans("],
    more: ["#limits", "Limiting effects"],
  },
  {
    title: "Exhaustive pattern matching",
    text: "<code>Search</code> is an algebraic data type with one variant for each kind of search, and only <code>Reader</code> carries a name. The <code>match</code> expression turns each variant into its query. Leaving a new <code>Search</code> variant unhandled here is a compile error.",
    find: ["pub type Search", "| All", "| Late", "| Reader(", "match search", "All =>", "Late =>", "Reader(name) =>"],
    beside: "match search",
    more: ["#choices", "Variants"],
  },
  {
    title: "Parameterized SQL queries",
    text: "The <code>sql</code> prefix is a standard library function. It receives the query text and the value of <code>name</code> separately, and the value is sent to the database apart from the statement. Text from a request cannot change the statement, preventing SQL injection.",
    find: ["Reader(name) =>"],
    more: ["#literals", "Checked literals"],
  },
  {
    title: "Derived encoding and decoding",
    text: "With <code>deriving</code> on <code>Loan</code>, the compiler generates the code that reads a <code>Loan</code> from a row by column name and writes it as JSON for <code>http.json</code>. There is no manual mapping and no runtime reflection.",
    find: ["type Loan", "database.query(", "http.json("],
    more: ["#data", "Typed data"],
  },
  {
    title: "Supplying an effect handler",
    text: "The <code>with</code> clause supplies a handler for the <code>Database</code> effect for the rest of the block. Because <code>loans</code> does not name PostgreSQL, the test below uses <code>with sqlite.in_memory</code> in the same place and calls <code>loans</code> unchanged, without a server.",
    sample: tested,
    find: ["with postgres.database("],
    more: ["#effects", "Effects and handlers"],
  },
  {
    title: "Standard library HTTP server",
    text: "The HTTP server is part of the standard library, and each request runs in its own task so a slow query does not hold up others. If <code>loans</code> fails, the client receives status 500 or 503 and the cause is logged. The server keeps running.",
    find: ["http.serve("],
    more: [docs("8-services.md#answering-requests"), "Answering requests"],
  },
];

/** The program with a number beside each line that has a note. The first note is open. */
function annotated(code) {
  const lines = code.split("\n");
  const placed = notes.map((note) => {
    const place = (part) => {
      const found = lines.flatMap((line, index) => (line.includes(part) ? [index] : []));
      if (found.length !== 1) throw new Error(`the note "${note.title}": \`${part}\` is not in one line of the service`);
      return found[0];
    };
    return { ...note, at: note.find.map(place), mark: place(note.beside ?? note.find.at(-1)) };
  });
  const numbers = placed.map(({ title, at, mark }, index) => `<button type="button" class="number" style="--mark: ${mark}" data-lines="${at.join(" ")}" aria-controls="note-${index + 1}" aria-label="Note ${index + 1}: ${title}">${index + 1}</button>`);
  const texts = placed.map(({ title, text, sample, more: [address, name] }, index) => `<li>
        <h2><button type="button" aria-controls="note-${index + 1}"><span aria-hidden="true">${index + 1}</span>${title}</button></h2>
        <div class="note" id="note-${index + 1}"><div>
          <p>${text}</p>${sample ? `\n          <pre><code>${highlight(sample)}</code></pre>` : ""}
          <p class="more"><a href="${address}">${address.startsWith("#") ? "In the tour" : "In the guide"}: ${name}</a></p>
        </div></div>
      </li>`);
  return `<div class="noted">
      <div class="listing">
        <div class="code"><div class="sheet"><div class="marks"></div><pre><code>${highlight(code)}</code></pre></div></div>
        ${numbers.join("\n        ")}
      </div>
      <ol class="notes">
      ${texts.join("\n      ")}
      </ol>
    </div>`;
}

const built = `$ asterion build
wrote ./dist/library
the program uses Async, Clock, Console, Env, HttpServer, Postgres`;

// What the tools say about a package that formats titles, after its new version also sends a request.
const audit = `$ asterion audit
the program uses Console, Http
titles  uses Http`;
const publish = `$ asterion publish
raise the first number of the version, because of these changes:
  first number: \`lib.format\` changed
    before: fn(title: String) -> String
    now:    fn(title: String) -> String does @std/net/http.Http
  second number: the public functions use \`Http\` for the first time
the version 1.0.1 is too low for these changes after 1.0.0: the
smallest one that they allow is 2.0.0`;

const principles = [
  ["Invalid states cannot be constructed.", "Algebraic data types restrict values to their valid variants, and exhaustive <code>match</code> expressions ensure every case is covered. The type system omits <code>null</code> and implicit conversions."],
  ["Side effects are explicit.", "A function without a <code>does</code> clause performs only pure computation. At build time, the compiler reports the full set of effects that a program can perform."],
  ["Failures cannot be ignored.", "Errors propagate through the <code>Fail</code> effect, and discarding a fallible result is a compile error. Cleanup still executes when an operation fails."],
  ["Memory is managed automatically.", "Ordinary application code requires no manual memory management. Values are immutable, and local reassignment is restricted to <code>let mut</code> bindings."],
  ["The language stays small.", "The design favors a compact core with a single idiomatic way to express each construct, omitting macros as well as classes and inheritance."],
];

const contents = [
  ["Programs", `Ahead-of-time compilation produces a single native Linux executable for x86-64 or arm64 with no external dependencies. The standard library covers ${link("1-language.md#arguments-and-options", "command-line options")}, ${link("1-language.md#files", "files")}, ${link("1-language.md#settings", "settings")}, ${link("1-language.md#dates-and-time-zones", "dates")}, and ${link("8-services.md#logs-numbers-and-traces", "logging")}.`],
  ["Services", `Built-in ${link("8-services.md#answering-requests", "HTTP server")} and ${link("8-services.md#asking-a-server", "client support")} covering ${link("8-services.md#tls", "TLS")}, HTTP/2, ${link("8-services.md#large-bodies-events-and-web-sockets", "WebSockets")}, ${link("8-services.md#grpc", "gRPC")}, ${link("8-services.md#signing-in", "sign-in")}, metrics, and tracing.`],
  ["Data", `Clients for ${link("8-services.md#sql-databases", "PostgreSQL, SQLite")}, ${link("8-services.md#redis", "Redis")}, ${link("8-services.md#kafka", "Kafka")}, and ${link("8-services.md#files-in-an-object-storage", "object storage")}, plus a separate package for ${link("8-services.md#dynamodb", "DynamoDB")}. Built-in support for ${link("1-language.md#json", "JSON")}, ${link("1-language.md#other-formats", "TOML, YAML, CSV")}, and exact ${link("1-language.md#numbers", "decimal arithmetic")}.`],
  ["Packages", `${link("1-language.md#11-packages", "Dependencies")} loaded from local directories and Git repositories, pinned by a lock file and accompanied by a summary of the effects each package uses.`],
  ["Tools", `A single command providing a ${link("7-tools.md#see-what-the-tests-miss", "test runner with coverage")}, a code formatter, a ${link("7-tools.md#step-through-a-program", "debugger")}, ${link("7-tools.md#read-the-documentation", "documentation generation")}, and a ${link("7-tools.md#in-your-editor", "language server")}.`],
];

const install = `git clone ${SOURCE}
cd asterion
just install`;
const first = `asterion new hello
asterion run hello
asterion test hello`;

const commands = (code) => `<div class="commands"><pre><code>${escape(code)}</code></pre><button type="button" data-copy hidden>Copy</button></div>`;
const list = (items) => items.map(([name, text]) => `<div><dt>${name}</dt><dd>${text}</dd></div>`).join("\n    ");

const chapter = ({ name, title, text, tries, tests, files, hidden = [], written }) => `
<article class="chapter" id="${name}"${tests ? " data-tests" : ""} aria-labelledby="${name}-title">
  <div class="prose">
    <h3 id="${name}-title">${title}</h3>
    ${text}
    <div class="tries">
      <p>Try a change:</p>
      ${tries.map(({ label, from, to }) => `<button type="button" aria-pressed="false" data-from="${escape(from)}" data-to="${escape(to)}">${label}</button>`).join("\n      ")}
    </div>
  </div>
  <div class="pane">
    <div class="head"><span>${files[0].label}</span><span class="buttons"><button type="button" class="reset">Reset</button><button type="button" class="run">${tests ? "Run tests" : "Run"}</button></span></div>
    ${files.map((file, index) => `${index > 0 ? `<div class="head part"><span>${file.label}</span></div>` : ""}<div class="code" data-file="${file.name}"><div class="sheet"><div class="flashes" aria-hidden="true"></div><div class="marks" aria-hidden="true"></div><pre><code>${highlight(file.code)}
</code></pre></div></div>`).join("\n    ")}
    ${hidden.map((file) => `<script type="text/plain" data-file="${file.name}">${file.code}</script>`).join("")}
    <div class="result">
      <div class="output"><pre>${rows(written)}</pre></div>
      <p class="status" role="status"></p>
    </div>
  </div>
</article>`;

export const page = (chapters, command) => `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>The Asterion programming language</title>
<meta name="description" content="Asterion is a functional language with typed algebraic effects and a large standard library. It compiles to native executables for Linux.">
<meta name="theme-color" content="#16231d">
<link rel="icon" href="favicon.ico" sizes="16x16 24x24 32x32 48x48 64x64">
<link rel="preload" href="fonts/caslon.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="style.css">
<script type="module" src="tour.js"></script>
</head>
<body>
<a class="skip" href="#about">Skip to the text</a>
<header>
  <a class="name" href="#top" aria-label="Asterion"><svg viewBox="4 4 92 92" width="32" height="32" aria-hidden="true">${logo}</svg><span>Asterion</span></a>
  <nav aria-label="Main"><a href="#library">Library</a> <a href="#tour">Tour</a> <a href="#install">Install</a> <a href="${docs("0-start.md")}">Guide</a> <a href="${SOURCE}" aria-label="Asterion on GitHub"><svg viewBox="0 0 16 16" width="26" height="26" fill="currentColor" aria-hidden="true"><path d="M8 0c4.42 0 8 3.58 8 8a8.013 8.013 0 0 1-5.45 7.59c-.4.08-.55-.17-.55-.38 0-.27.01-1.13.01-2.2 0-.75-.25-1.23-.54-1.48 1.78-.2 3.65-.88 3.65-3.95 0-.88-.31-1.59-.82-2.15.08-.2.36-1.02-.08-2.12 0 0-.67-.22-2.2.82-.64-.18-1.32-.27-2-.27-.68 0-1.36.09-2 .27-1.53-1.03-2.2-.82-2.2-.82-.44 1.1-.16 1.92-.08 2.12-.51.56-.82 1.28-.82 2.15 0 3.06 1.86 3.75 3.64 3.95-.23.2-.44.55-.51 1.07-.46.21-1.61.55-2.33-.66-.15-.24-.6-.83-1.23-.82-.67.01-.27.38.01.53.34.19.73.9.82 1.13.16.45.68 1.31 2.69.94 0 .67.01 1.3.01 1.49 0 .21-.15.45-.55.38A7.995 7.995 0 0 1 0 8c0-4.42 3.58-8 8-8Z"/></svg></a></nav>
</header>

<main>
<section id="top">
  <h1>Asterion is a functional language with typed algebraic effects and a large standard library.</h1>
  <p class="lead">A function’s type lists its effects, such as querying a database or failing, and the compiler checks that list for a program and for the packages it depends on. Values are immutable, and each program compiles to a single native executable. The web service below is complete, and everything it imports is in the standard library.</p>
  <div class="opening">
    ${annotated(service)}
    <pre><code>${escape(built)}</code></pre>
  </div>
</section>

<section id="about" class="split" aria-labelledby="about-title">
  <h2 id="about-title">Why it exists</h2>
  <div>
    <p>Asterion is built for ordinary applications, though some of its ideas come from programming language research. It is a small ML-family functional language with static types: a feature has to earn its place in a real program, and there is one way to do each thing. Asterion includes a large standard library, and each program builds into one Linux executable that needs nothing else installed.</p>
    <p>Values are immutable, while an array or map held by only one variable is changed in place. Operations outside pure computation are algebraic effects: a function’s type lists them after <code class="d">does</code>, and a handler supplies the implementation. Failure, dependencies, test doubles, and waiting all use the same mechanism.</p>
  </div>
  <h2>Principles</h2>
  <div class="principles">
    ${principles.map(([name, text]) => `<p><strong>${name}</strong> ${text}</p>`).join("\n    ")}
  </div>
</section>

<section id="library" class="split" aria-labelledby="library-title">
  <h2 id="library-title">Standard library</h2>
  <div>
    <p>The standard library covers networking, databases, authentication, logging, data formats, and system interfaces in one place. PostgreSQL and SQLite share a single interface, and every part of the library provides a handler for tests that needs nothing outside the program, such as an in-memory database.</p>
  <dl class="pairs">
    ${list(contents)}
  </dl>
  <p class="example">The <code>std/system/args</code> module reads the arguments of a command into a record. Fields on the record become typed options, and documentation comments become the help text. A wrong or misspelled option is reported with a suggestion and exit code 2.</p>
  <div class="terminal"><pre><code>${highlight(shelve)}</code></pre><pre><code>${escape(command)}</code></pre></div>
  </div>
  <h2>What it is built on</h2>
  <div>
    <p>The parts that are hard to get right come from established Rust and C libraries. HTTP runs on <a href="https://hyper.rs">hyper</a> and <a href="https://tokio.rs">Tokio</a>, TLS on <a href="https://github.com/rustls/rustls">rustls</a>, Kafka on <a href="https://github.com/confluentinc/librdkafka">librdkafka</a>, and SQLite is SQLite itself. Asterion has no cryptographic algorithms of its own: they come from <a href="https://github.com/briansmith/ring">ring</a>, <a href="https://github.com/RustCrypto/password-hashes">argon2</a>, and <a href="https://github.com/pq-code-package/mlkem-native">mlkem-native</a>. Native code is generated by <a href="https://cranelift.dev">Cranelift</a>.</p>
    <p>The layer above is written in Asterion, including the clients for Redis and object storage and the readers for JSON and YAML. It is tested against real servers and public test suites.</p>
  </div>
  <h2>Checked dependencies</h2>
  <div>
    <p>Because effects appear in function types, <code>asterion audit</code> lists the system effects each dependency can use. Here, the <code>titles</code> package originally only formatted a title; when a new version also sends a request, the audit lists <code>Http</code> next to <code>titles</code>.</p>
    <p>When releasing a package, <code>asterion publish</code> compares its public declarations and effects with earlier versions and refuses a version number that is too low for what changed. Adding <code>Http</code> to <code>lib.format</code> prevents publishing as <code>1.0.1</code> after <code>1.0.0</code>; the smallest allowed version is <code>2.0.0</code>.</p>
    <div class="terminal"><pre><code>${escape(audit)}</code></pre><pre><code>${escape(publish)}</code></pre></div>
  </div>
</section>

<section id="tour" aria-labelledby="tour-title">
  <h2 id="tour-title">Tour</h2>
  <p class="lead">The sixteen programs below run through the real Asterion compiler directly in your browser, and each one can be edited in place. <span class="pointing">Underlined phrases highlight the corresponding lines of code.</span></p>
  <nav class="chapters" aria-label="Chapters of the tour">${chapters.map(({ name, title }) => `<a href="#${name}">${title}</a>`).join(" ")}</nav>
  ${chapters.map(chapter).join("\n")}
</section>

<section id="status" class="split" aria-label="Status">
  <h2>What is missing</h2>
  <div>
    <p>Asterion has not yet reached a first release, and the language still undergoes breaking changes. Compiled programs run on Linux only. There is no package registry, and only a few packages exist.</p>
  </div>
  <h2>A note on Asterion</h2>
  <div>
    <p>Asterion is partly artistic expression and partly a way to explore the limits of language design. It is written with no expectation that it will be used in production, least of all for critical software. AI is used in its development.</p>
  </div>
</section>

<section id="install" class="split" aria-labelledby="install-title">
  <h2 id="install-title">Install</h2>
  <div>
    <p>Until a release is published, Asterion must be built from source on Linux, which requires a C compiler alongside <a href="https://rustup.rs">Rust</a> and <a href="https://just.systems">just</a>.</p>
    ${commands(install)}
    <p>Once installed, create a project and run its program and tests:</p>
    ${commands(first)}
    <p>The <a href="${docs("0-start.md")}">guide</a> walks through three complete programs. Separate references document <a href="${docs("1-language.md")}">the language</a> and <a href="${docs("4-library.md")}">the standard library</a>, as well as <a href="${docs("8-services.md")}">writing services</a>.</p>
  </div>
</section>
</main>

<footer>Licensed under <a href="${SOURCE}/blob/main/LICENSE-MIT">MIT</a> or <a href="${SOURCE}/blob/main/LICENSE-APACHE">Apache 2.0</a>.</footer>
</body>
</html>
`;
