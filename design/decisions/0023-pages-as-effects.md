# 0023 — Pages as Effects

**Date:** 2026-12-18

**Later:** pages are written as components ([0028](0028-components.md)). The runners with a model, messages, and commands that this record names (`ui.run`, `ui.run_page`, `ui.call`, and `Cmd`) are gone.

## Context
A page of `examples/ui` was a pure function that returns a tree:

```ml
div([class("add-form")], fields.concat(error))
```

Real code with it, `examples/notes_web/src/view.ast`, showed what that costs. A child that is there only sometimes needs a list and `concat`, as `error` above, or an empty `text("")` in its place. A list of notes needs `map`. An attribute that is there only sometimes needs a `Bool` argument, as `disabled(model.is_adding)`. The parts of an element come in two lists, and a part that gives several children has to return a list instead of an element. None of this is hard, but every condition and loop is written in a second way that ordinary code does not use.

We wanted to try another shape, on the same real page, before deciding anything for the language.

## The two shapes
**A returned tree.** `view(model) -> Html[Msg]`. The tree is a value: a test compares it, and the page compares two of them to change only what differs. Conditions and loops are expressions that make lists.

**Emitted elements.** `view(model) -> Unit does Page[Msg]`. The view says what is on the page, one element after another, through an effect; the handler decides what that means. Conditions and loops are the ordinary statements of the language:

```ml
fn add_form(model: Model) -> Unit does Page[Msg] {
  div {
    class("add-form")
    button {
      on_click(Msg.Add)
      if model.is_adding { disabled() }
      text("Add")
    }
    if let Some(message) = model.draft_error { span { text(message) } }
  }
}
```

An element is a function that takes a block. The attributes and the handlers of events are emitted inside the block too, and belong to the element around them, so there are no lists at all. The block is written after the call, `div { class("add-form") ... }` (`[EXP-50]`).

## Choice
This is tried as a library in `examples/ui`, next to `ui/html`, which stays. `examples/notes_web` uses it.

**The effect has four operations:** `open(name)`, `close()`, `attribute(attribute)`, and `text(content)`. `div`, `class`, `on_click`, and the others are ordinary functions on top. A key is one more kind of attribute (below). One operation `element(name, body)` would have been fewer, but an operation with a function as its argument would need a row for the effects of that function in the effect itself, and every handler would have to run the body under itself again. With `open` and `close`, an element is `open`, then the body, then `close`, and a handler only keeps a stack.

**Attributes come before the first child.** An attribute after a child is a panic in every handler, with a message that says so. So a handler can write HTML text while the view runs, without keeping the element until it ends. Allowing it would cost nothing in a tree, but the view would then mean different things for different handlers.

**A list says which item is which with `key`.** `key("${note.id}")` in the body of an element is kept in the tree and not written into HTML. The page keeps the element of each key when the list changes: it removes the elements of the keys that are gone first, so the others need not move, and when one has to move, it gives the focus and the selected text back. Without keys, children are matched by their place, as before. In headless Chrome, deleting the middle note of three while the last one was in edit kept the field, its focus, and its text with keys; without them, the field was made again and the focus was gone.

**Messages flow as before:** `on_click(Msg.Add)`, and `on_input(Msg.DraftTitle)` with a function from the new text to a message. A part with messages of its own type is used through `wrap(Msg.Cart) { cart.view(model.cart) }`. `wrap` is a handler, not an operation: it handles `Page[Cart]` and passes each operation on to `Page[Msg]`, with the messages changed.

**Three handlers, each a function of the library:**
- `tree.tree` collects the elements into a value of `Html[Msg]` of `ui/html`. Tests use it with the helpers that were there: `render`, `click`, `type_into`.
- `markup.markup` writes HTML text while the view runs, with `&`, `<`, `>`, and `"` written as references, without end tags for elements such as `input`, and with the text of a `textarea` as its content. It needs no page, so `examples/notes_api` sends the first page with the list in it (below).
- `ui.run_page` shows the page in the browser: it builds the tree with `tree.tree` and lets `page.js` change the page to match it, as `ui.run` does.

**A second, optional effect speaks intent.** `Ui[Msg]` has three operations, `begin(part)`, `end()`, and `show(piece)`, and words such as `section(title, body)`, `field(label, value, on_change)`, `action(label, kind, on_press)`, `problem(message)`, `list`, and `row(key, title, body)`. It says what is there, not what it looks like. Two handlers turn it into `Page`: a plain design and a compact one, with other elements and other class names. `?design=compact` in the address of the notes page picks the second, with no change to the view. A third handler, `terminal.lines`, does not use `Page` at all and writes lines of text.

A view MAY use both: `does Ui[Msg], Page[Msg]`. A design handles only `Ui`, so the elements of `Page` pass through it in their place. The notes page uses `Page` for two parts that no word of `Ui` fits: the line with the numbers, and the search box, which has no label and filters while people type. A view that also names `Page` cannot run under `terminal.lines`; the compiler says that the closure `can use the effect Page[i32], but this closure should not`.

## What the language gives, and what stays a library
The language gives only effects and, soon, the block after a call. Everything else is a library: the effects `Page` and `Ui`, the elements, the designs, and the handlers. Nothing in the compiler knows about pages.

## What it costs
- **Inference of messages.** `on_click(Add)` in a view that returns a tree found `Msg` from the type of the result. A view that returns `Unit` has `Msg` only in its row, and a variant of a type from another module is not found from there: `on_click(Add)` is an error, and the view writes `Msg.Add`. The same happens to a tree that is collected from a closure and put into a variable without a type. Later, `[TYP-40]` let the effects of a call find the type: `on_click(Add)` in a view with `does Page[Msg]` works again, and so does the tree in a variable.
- **Lists in handlers.** A variable that a clause of a handler changes is not changed in place (decision 0022), so a handler that pushed children onto an array took between 1.1 and 2.4 seconds for a list of 20,000 elements under Node 26, against 0.12 seconds for the returned tree that a loop builds. It keeps lists instead, which grow at the front, and now takes 0.14 seconds. Every handler that collects has to know this.
- **The browser still compares trees.** The handler for the page builds a whole tree each time and compares it with the page. A handler that changes the page directly while the view runs would need no tree, but it would have to know, at each `open`, which element of the page to compare with, which is what the key and the place already say; it would also need foreign calls from inside the clauses for every element, also for those that did not change. We did not build it, and measured nothing about it.
- **Places shift.** A returned tree often kept an empty `text("")` where a part was missing, so the children after it kept their places. Emitted views leave the part out. With matching by place, more elements are made again; keys are the answer for lists.
- **A test could not catch a panic**, so the rule about attributes after a child was not tested. `assert_panics` (`[MOD-30]`) can now do it.
- **The service trusts foreign code that it does not run.** To write the first page, `examples/notes_api` depends on `examples/notes_web` and `examples/ui`. `ui` has `extern` declarations for the browser, so the service has to list it under `[trust]`, although its build contains no foreign code. Later, `[PKG-11]` asked for trust only when the program reaches foreign code, and the service no longer lists `ui`.

## The first page
**Before:** the service wrote the first page with a type of its own, `Loaded`, the list and the stats, which it filled from the store and put into the page as JSON; the page decoded it and started from `start_with(loaded)`. Each page needed such a type, a second start, and a service that knew which data the start loads. Text that people typed into a field before the script ran was lost, and the rows of the list were made again, because the server writes no keys: in headless Chrome, 14 of 26 elements stayed. And the JSON wrote `</` as `<\/`, which still let `<!--` in a note change how the browser reads the element.

**Now:** the service runs the page's own `start`, `update`, and view with `ui.first_page`, and answers the calls of the start with the handler that answers them over HTTP, in the same process. The commands are done by `ui.settle`, which gives each answer to `update` at once, as `ui.play` does, and stops at what the server should not do. The page plays the same start again with the answers that the server used.

**Answers travel, not the model.** We weighed two ways for the page to start where the server ended:
- (a) The model as JSON in the page. Simple to explain, but every type in the model needs `Codec`, also those that have nothing to do with the server: `remote.Live` is opaque and holds the changes that wait, a model may hold a function (a `kept` message), and a field that only the page needs becomes part of what the server sends. A model would no longer be free.
- (b) The answers of the first calls in the page, and the page plays its start again with them. Only what already travels between the two needs to be JSON: the request and the response, as text. This works because `update` is pure and the start is the same code on both sides, so the page asks for the same requests in the same order. We built (b). A request is matched by method, URL, headers, and body, and each answer is used once, so a start that asks twice for the same URL gets the two answers in their order. A request that is not in the page, as from a page of another version, is sent as usual. The page reads the answers in `page.js`, not with the JSON of `std/json`: a first version decoded them in Asterion, and then every page of `ui`, also one that no server writes, such as `examples/counter`, got the parts `decimals` and `text` of the runtime (`[PKG-23]`). `answers.take` finds an answer as `page.js` does, for the tests.

**What the server does, and what it leaves.** Only `GET` is answered: loading a page must change nothing (`[PRG-21]`). A time (`After`), a stream, a request that the handler does not answer, an answer that is not text in UTF-8, and every request after `ui.most_first_calls()`, 16, are left for the page, so a page whose commands never end still gets its first page. The call carries the `cookie` and `authorization` of the request for the page (`ui.sent_by`), so the handler of the API, which can ask `Caller` (`[PRG-22]`), sees whoever asked for the page. The page is sent with `cache-control: no-store`.

**Taking over.** The first `show` of the page compares the view with the elements that the server wrote, as it compares with its own later. An element of the server has no key yet, so on that first draw it is taken for the key at its place. A field whose text differs from what the server wrote was typed into: the text stays, and its handler of `input` runs, so the model gets it. In headless Chrome, all 26 elements of the page stayed, and a title typed while the script was held back kept its text and its focus. A click before the script has run is lost.

**Escaping.** Text and attribute values are escaped by `markup`. In the JSON every `<` is written as `\u003c`, which JSON reads as `<` and which can only be inside a string, so neither `</script>` nor `<!--` can end or change the element.

**The stream still loads once.** The list in the page has a version, but the stream of changes starts when it opens, and the page does not know at which version. A note added between the first page and the stream would be lost, so the page loads the list when the stream opens, as before; the browser test adds a note in that time and sees it. If `Opened` carried the version of the service, the page could skip the load when nothing changed: a change of `Event` and `Heard` of `std/remote` and of `[PRG-24]`, not done here.

**Measured** in headless Chrome, with three notes, on a busy machine: a page that loads its data with its script showed its first note after a median of 168 ms and three requests (`main.js`, `page.js`, `list`); the first page shows it as the HTML is read, after a median of 11 ms and with no request. After the script, the page sends no `list` and no `stats` before its stream opens.

## Systems that work this way
- **Jetpack Compose** emits a tree through calls in a function that returns nothing; its runtime is the handler and keeps the tree between calls. Its Material layer is a set of words of intent on top of a lower layer of layouts and drawing, as `Ui` is on top of `Page`.
- **SwiftUI** has controls that say intent, such as `Button` and `Toggle`; the platform decides what they look like, which is what a design does here.
- **React** separates components from renderers: the same components can go to the page, to HTML text on a server, or to a test renderer, as the three handlers of `Page` do.
- **Immediate-mode GUIs**, such as Dear ImGui, call one function per element each frame and keep no tree in the program.
- **Tagless final interpreters** write a program against an interface and run it with several implementations of it. An effect with several handlers is the same idea, with the handler chosen where the view is called.

## What was not decided
- Whether `ui/html` and `ui.run` go away. `examples/counter` and `examples/cart` still use them.
- Where the library lives: in `examples/ui`, in a package of its own, or in the standard library.
- Styling: the designs use class names that `index.html` styles.
- Whether a design should be a value instead of a handler.

## Reconsider if
- `Msg` can be found from the row of the view; then `Msg.Add` is `Add` again.
