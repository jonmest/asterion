# 0023 — Pages as Effects

**Date:** 2026-12-18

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
- `markup.markup` writes HTML text while the view runs, with `&`, `<`, `>`, and `"` written as references, without end tags for elements such as `input`, and with the text of a `textarea` as its content. It needs no page, so `examples/notes_api` sends the first page with the list in it. The list and the stats also go into the page as JSON, and the script starts from them instead of loading them again.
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
