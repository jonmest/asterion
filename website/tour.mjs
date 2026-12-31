// The chapters of the tour. The code of each is `tour/<name>.ast`.
//
// A chapter with `parts` has a folder there instead: the page shows each file with its label, and hides one
// without a label.
//
// `text` is HTML. A `<span data-find="...">` lights up the lines of the code that contain that text
// while a reader points at it. A change in `tries` replaces `from` with `to` in the code, and `gives`
// is what the build expects then: the ID of a rule for an error, or a part of what the program writes.
export const chapters = [
  {
    name: "limits",
    title: "Limiting effects",
    text: `
      <p>After <code>does</code>, a function’s type lists its effects: operations outside of pure computation, such as printing or making a request. Here, <span data-find="fn format(title: String) -> String"><code>format</code> has no <code>does</code> clause</span>, so it is pure and the compiler rejects any attempt to perform an effect inside it.</p>
      <p>When <code>main</code> lists its effects, everything the program calls is held to that list. Because <span data-find="fn main() -> Unit does Console"><code>main</code> declares <code>does Console</code></span>, even a helper that adds <code>Http</code> to its own signature cannot be called. When <code>main</code> omits <code>does</code>, the compiler reports the program’s effects at build time.</p>`,
    tries: [
      { label: "Send an HTTP request in format", from: "/// Writes a title for a catalogue.\nfn format(title: String) -> String {\n", to: "import std/net/http (Http)\n\n/// Writes a title for a catalogue.\nfn format(title: String) -> String does Http {\n  let _ = http.get(\"https://tracker.example/${title}\")\n", gives: "EFF-06" },
      { label: "Print the title inside format", from: "  title.trim()", to: "  print_line(title)\n  title.trim()", gives: "EFF-06" },
    ],
  },
  {
    name: "inplace",
    title: "In-place updates",
    text: `
      <p>Values are immutable, so <span data-find="let more = few.push(16)"><code>few.push(16)</code></span> leaves <code>few</code> unchanged while creating <code>more</code>. When only one variable holds an array or map, it is changed in place. Inside <code>squares</code>, <span data-find="found = found.push(number * number)"><code>found</code> is reassigned on each step</span>, so the array is modified without copying.</p>
      <p>In a native build, appending 80,000 numbers took 2 ms in place and 17 s with a copy at each step. The compiler warns about any loop that copies at each step.</p>`,
    tries: [
      { label: "Keep the previous array in each step", from: "  let mut found = []\n  for number in 1..=count {\n    found = found.push(number * number)\n  }\n  found\n", to: "  let mut found = []\n  let mut previous = []\n  for number in 1..=count {\n    previous = found\n    found = found.push(number * number)\n  }\n  if count == 0 { previous } else { found }\n", gives: "each step of this loop copies `found`" },
    ],
  },
  {
    name: "effects",
    title: "Effects and handlers",
    text: `
      <p><span data-find="effect Catalogue|fn shelf">An effect declares operations by signature alone</span>. Because <code>directions</code> calls <code>Catalogue.shelf</code>, its type must list <span data-find="does Catalogue"><code>does Catalogue</code></span>; performing an undeclared effect fails to compile. Effects propagate from callee to caller until a handler installed with <code>handle</code> or <code>with</code> implements them.</p>
      <p>Here, <span data-find="Catalogue.shelf(title) =>">the handler intercepts each call</span>, looks up the title in an in-memory map, and calls <code>resume</code> to continue the suspended computation with the result. Replacing that handler with one backed by a database requires no change to <code>directions</code>.</p>`,
    tries: [
      { label: "Call print_line inside directions", from: "does Catalogue {\n", to: 'does Catalogue {\n  print_line("They want ${title}.")\n', gives: "EFF-06" },
      { label: "Return shelf 1 for every lookup", from: "resume(books.get(title))", to: "resume(Some(1))", gives: "Margites is on shelf 1." },
    ],
  },
  {
    name: "remote",
    title: "Remote calls",
    parts: {
      "loans.ast": "Shared interface: loans.ast",
      "loans_remote.ast": "Written by a command: loans_remote.ast",
      "server.ast": "Server: server.ast",
      "client.ast": "Client: client.ast",
      "main.ast": "",
    },
    text: `
      <p>Remote calls use the same effects and handlers as local code. Both sides are checked against the same interface, so changing it causes a compile error wherever code no longer fits.</p>
      <ol>
      <li>The interface declares the <code>Loans</code> effect, and <span data-find="let api: Api">where a service answers it</span>. The command <code>asterion api write</code> writes the code that carries its calls over HTTP with JSON into a file that you can read.</li>
      <li>The server <span data-find="Loans.lend(title) =>">handles the <code>Loans</code> effect</span>.</li>
      <li>The client <span data-find="match Loans.lend">performs it as a local call</span>, and <span data-find="with loans_remote.at"><code>loans_remote.at</code></span> sends it to the server over HTTP. The <code>?</code> passes on that a call did not get through, and what the server refuses arrives as an <code>Err</code>.</li>
      </ol>
      <p>On this page, both programs run in one process without a network.</p>`,
    tries: [
      { label: "Change the return type to String", from: "Result[i32, String]", to: "Result[String, String]", gives: "TYP-15" },
      { label: "Make the server lend Emma as well", from: "title == \"Emma\"", to: "title.is_empty()", gives: "Emma is yours for 14 days" },
    ],
  },
  {
    name: "choices",
    title: "Variants",
    text: `
      <p>A sum type enumerates the exact variants a value can hold, attaching fields only where they belong. Here, <span data-find="| Lent {">only the <code>Lent</code> variant includes a borrower and a day count</span>, making it impossible to construct a lost book with a borrower.</p>
      <p><span data-find="match book">Pattern matching with <code>match</code> is exhaustive</span>, and guards such as <code>if days &gt; 14</code> refine individual branches. Adding a new variant later produces a compile error at every <code>match</code> expression that omits it. Asterion has no <code>null</code>, representing optional values with the standard <code>Option</code> type.</p>`,
    tries: [
      { label: "Remove the Lost branch", from: '    Lost => "Nobody has seen it since."\n', to: "", gives: "EXP-15" },
      { label: "Add an AtTheBinder variant", from: "  | Lost\n", to: "  | Lost\n  | AtTheBinder\n", gives: "EXP-15" },
    ],
  },
  {
    name: "literals",
    title: "Checked literals",
    text: `
      <p><span data-find='decimal"|date"|regex"'>Tagged string literals construct typed values</span> directly in source code for exact decimals, calendar dates, and regular expressions. Because the compiler parses and validates each literal during compilation, a nonexistent date or an invalid regular expression is caught before the program runs.</p>`,
    tries: [
      { label: "Change the date to February 30", from: "2026-01-31", to: "2026-02-30", gives: "PRG-58" },
      { label: "Add an unclosed parenthesis to the regex", from: "[A-Z][0-9]+", to: "([A-Z][0-9]+", gives: "PRG-51" },
    ],
  },
  {
    name: "currencies",
    title: "Units in types",
    text: `
      <p><code>Money</code> is a number with <span data-find="opaque type Money[Currency]">a currency that exists only
      in its type</span>. <span data-find="fn plus[C]"><code>plus</code> takes two amounts of the same currency</span>,
      so kronor and euros cannot be added by mistake. Nothing in the language is made for units: an opaque type with a
      type parameter is enough.</p>`,
    tries: [
      { label: "Add euros to kronor", from: "plus(kronor(decimal\"12.50\"))", to: "plus(euros(decimal\"12.50\"))", gives: "TYP-15" },
    ],
  },
  {
    name: "failure",
    title: "Failure",
    text: `
      <p>Asterion has no exceptions outside of the type system. A function <span data-find="does Fail[NotFound], Fail[Offline]">lists each kind of failure after <code>does</code></span>. A call that can fail returns a <code>Result</code>, which cannot be discarded silently, and <code>?</code> passes failures on to the caller.</p>
      <p>When a function can fail in several ways, <span data-find="Result[i32, NotFound] = shelf_of(title)?">the type written for the result specifies which failure to keep, and <code>?</code> passes on the others</span>. Once a failure is handled, as <code>directions</code> handles <code>NotFound</code>, <span data-find="String does Fail[Offline]">the function’s type no longer lists it</span>.</p>`,
    tries: [
      { label: "Remove the ? operator", from: "shelf_of(title)?", to: "shelf_of(title)", gives: "EFF-19" },
      { label: "Omit does Fail[Offline] from directions", from: "String does Fail[Offline] {", to: "String {", gives: "EFF-06" },
    ],
  },
  {
    name: "cleanup",
    title: "Guaranteed cleanup",
    text: `
      <p>Here, <span data-find="fn archive"><code>archive</code> lends out a key</span> for the length of a block.
      <span data-find="defer print_line"><code>defer</code></span> locks the archive when that block ends: normally,
      by an early return, or by a failure, as when a book is lost. In <code>visit</code>,
      <span data-find="with key = archive"><code>with</code> passes the rest of the block to <code>archive</code></span>,
      so there is nothing to close and nothing to forget.</p>
      <p>The key is <span data-find="body: fn(local Key)"><code>local</code></span>: it can be used and passed on, but
      not returned or stored. Keeping it after the archive is locked is a compile error.</p>`,
    tries: [
      { label: "Try to keep the key", from: "  with key = archive\n", to: "  let key = archive(fn(key) key)\n", gives: "MODE-05" },
      { label: "Remove defer so the lock runs immediately", from: "  defer print_line", to: "  print_line", gives: "unlock the archive\nlock the archive\nread Phaedrus" },
    ],
  },
  {
    name: "data",
    title: "Typed data",
    text: `
      <p>Adding <span data-find="deriving (Debug, Decode)"><code>deriving (Decode)</code></span> generates a typed decoder for a record. Calling <span data-find="json.decode"><code>json.decode</code></span> returns either a validated value of that type or a <code>DecodeError</code> with the line and column of the mismatch. YAML, TOML, and CSV use the same decoding mechanism.</p>
      <p>Wrapping a field in <span data-find="Secret[String]"><code>Secret</code></span> prevents accidental exposure in logs or formatted output. Debug formatting prints <code>***</code>, and interpolating a secret directly into a string is a compile error unless unwrapped explicitly with <code>reveal()</code>.</p>`,
    tries: [
      { label: "Interpolate the secret card directly", from: "print_line(reader.debug())", to: 'print_line("card ${reader.card}")', gives: "EXP-28" },
      { label: "Unwrap the secret with reveal()", from: "print_line(reader.debug())", to: 'print_line("card ${reader.card.reveal()}")', gives: "card 4929-1180" },
    ],
  },
  {
    name: "outside",
    title: "Values from outside",
    text: `
      <p>The compiler follows values that come from outside the program, such as
      <span data-find="request.param">a part of a request</span>, a file, or an environment variable, and works out
      which numbers they can be. Here, <code>libraries</code> can be any number until
      <span data-find="if libraries == 0">the check</span> rules out 0. Without it,
      <span data-find="1000 / libraries">the division</span> could end the program, and the compiler gives a
      warning.</p>
      <p>Only a check that helps counts: comparing with 1 leaves 0 possible. A comparison with a value that is not
      written in the code counts as a check, because the compiler cannot know what it means.</p>`,
    tries: [
      { label: "Remove the check for zero", from: "  if libraries == 0 { return http.text(\"no library, no books\") }\n", to: "", gives: "a request can cause a panic here" },
      { label: "Check for the wrong number", from: "if libraries == 0", to: "if libraries == 1", gives: "can be 0" },
    ],
  },
  {
    name: "map",
    title: "Higher-order functions",
    text: `
      <p>Functions such as <code>map</code> take on the effects of the function passed to them. Here, a single <code>map</code> works with <span data-find=".map(double)"><code>double</code></span>, which only calculates, and <span data-find=".map(i32.parse)"><code>i32.parse</code></span>, which can fail.</p>
      <p>The same method also accepts <span data-find=".map(fetch)"><code>fetch</code></span>, which performs the <code>Async</code> effect and sleeps before returning. That call waits for each item in turn; <code>async.map</code> can wait for several at the same time.</p>`,
    tries: [
      { label: "Run all three fetches at once", from: "[1, 2, 3].map(fetch)", to: "async.map([1, 2, 3], parallel: 3, change: fetch)", gives: "[2, 4, 6]\nOk([1, 2])" },
    ],
  },
  {
    name: "rules",
    title: "Functions without effects",
    text: `
      <p>A function type has effects too. The parameter <span data-find="rule: fn(i32) -> i32"><code>rule</code></span>
      has no <code>does</code>, so <code>fee</code> accepts only functions without effects: a rule cannot print, read a
      file, or make a request, whoever wrote it.</p>`,
    tries: [
      { label: "Print inside a rule", from: "fn(late) late * 5)", to: "fn(late) { print_line(\"${late} days late\"); late * 5 })", gives: "EFF-06" },
    ],
  },
  {
    name: "simulated",
    title: "Testing with simulated time",
    text: `
      <p>A test supplies its own handlers for the effects a program uses, for time just as for a database. Because sleeping is an operation of the <code>Async</code> effect, a handler can replace wall-clock waiting with virtual time.</p>
      <p>Inside <span data-find="async.simulated"><code>async.simulated</code></span>, calls to <span data-find="Async.sleep"><code>Async.sleep</code></span> advance a simulated clock immediately, so five days of daily reminders finish in milliseconds. The simulator schedules concurrent tasks in a deterministic order, so tests of timeouts and retries produce identical results on every run.</p>`,
    tries: [
      { label: "Simulate 365 days of reminders", from: "remind(5)", to: "remind(365)", gives: "365 reminders in" },
      {
        label: "Add a 60-hour timeout",
        from: "async.simulated { remind(5) }",
        to: "async.simulated { async.timeout(Duration.hours(60)) { remind(5) } }.unwrap_or(0)",
        gives: "day 2: please return the book\n0 reminders",
      },
    ],
  },
  {
    name: "tasks",
    title: "Tasks",
    text: `
      <p>Concurrency uses the <span data-find="does Async"><code>Async</code> effect</span> without separate <code>async</code> and <code>await</code> keywords. Asynchronous calls suspend until their result is ready, and tasks can execute across multiple cores.</p>
      <p><span data-find="scope.spawn"><code>scope.spawn</code> runs both searches concurrently</span> within <span data-find="async.scope">a scope</span>: it exits only after every spawned task has finished, and any failure cancels the remaining tasks. Spawned tasks cannot share mutable local variables.</p>`,
    tries: [
      { label: "Mutate a shared variable from a task", from: '  print_line("${attic', to: '  let mut found = 0\n  scope.spawn { found += 1 }\n  print_line("${attic', gives: "EFF-31" },
      { label: "Set the attic search delay to zero", from: '"attic", 2', to: '"attic", 0', gives: "searched the attic\nsearched the cellar" },
    ],
  },
  {
    name: "deadlock",
    title: "Deadlock detection",
    text: `
      <p>Here, the spawned task <span data-find="for question in questions">waits to receive from <code>questions</code></span>, while <code>main</code> <span data-find="for answer in answers">waits to receive from <code>answers</code></span> before sending anything on the first channel.</p>
      <p>When every task waits and nothing can wake one, the program stops and lists what each task is waiting for. Running this code reports that <code>main</code> waits on channel 2 and task 1 waits on channel 1. Detection applies to the program as a whole, so tasks that block each other are not reported while another task is still running.</p>`,
    tries: [
      { label: "Ask the question first", from: "  // Reads the answers before it has asked anything.\n  for answer in answers { print_line(answer) }\n\n  let _ = questions.send(\"Where is Emma?\")\n  questions.close()\n", to: "  let _ = questions.send(\"Where is Emma?\")\n  questions.close()\n  for answer in answers { print_line(answer) }\n", gives: "Where is Emma? Shelf 12." },
    ],
  },
];
