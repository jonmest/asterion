# 0027 — Components

**Date:** 2026-12-19

**Status:** proposed. Nothing of the language changed. `examples/notes_components` tries it beside `examples/notes_web` (a model, messages, and `update`) and `examples/notes_flow` (flows).

## Context
A page of `examples/ui` keeps everything in one model, and every change is a message that one `update` handles. The notes page has 20 messages, and the story of one action is cut into several arms of `update`. Flows (0026) put the story of one action back into one piece of code, but the model, the messages, and `update` stay.

Most pages that people build today are rich and interactive. We wanted the part of a page to be the thing that a developer writes: a *component* that keeps what only it needs, loads its own data, and says in plain code what happens when people use it, with no `Msg`, `Cmd`, `Model`, or `update` in sight, and with pages and their addresses as values above it.

## The rule that holds
**A draw changes nothing. State changes only through changes that are recorded as values and applied by pure functions. Code that waits is a flow.**

So a test lists the changes of a session and compares states, the same changes on the same draws give the same session, and a server draws the first page without a browser.

## The design
```ml
fn note_form(on_added: kept fn(NoteView) -> Unit does Action) -> Unit does View {
  component("new note") {
    let form = state_with(draft.filled("", ""), draft.edited)
    intent.section("New note") {
      note_fields(form)
      button("Add", Main) {
        if let Some(note) = sent(form, fn(input) ask(notes { Notes.add(input) })) {
          form.send(Cleared)
          on_added(note)
        }
      }
      if let Some(message) = form.now().errors.other { intent.problem(message) }
    }
  }
}

fn notes_page() -> Unit does View {
  let query = state("")
  let searched = query.now()
  let list = live(notes { Notes.list(searched) }, changes(), fn(notes, change) {
    listed_after(notes, change, searched)
  })
  let stats = live(notes { Notes.stats() }, changes(), fn(_, change) Some(stats_of(change)))
  let refresh = fn() {
    list.reload()
    stats.reload()
  }
  intent.screen("Notes") {
    stats_line(stats)
    note_form(on_added: fn(_) refresh())
    search_box(query)
    updates_line(data.updates(changes()))
    notes_part(list, searched, refresh)
  }
}

pub fn app() -> Routes {
  routes.routes([route("/", notes_page), route_with("/notes/:id", note_id, note_page)])
}
```

The library is in `examples/ui`: `components` (the words), `named` (`state_with`), `data` (`load`, `live`), `session` (the one value and its changes), `routes`, `screen` (the browser, the first page, the terminal), and `visit` (tests). 1,530 lines with `visit` for tests and 25 lines of JavaScript.

- **Two effects.** A component has `does View`, which is `Ui[Event], Page[Event], Parts, State` (`[EFF-37]`). The code of a button has `does Action`, which is `Changes, State`. `Parts` (make a state, enter a component, ask for a load) is only in a draw, and `Changes` (set, call a service, go to an address) only in an action. So a component that calls `set` while it draws, a block that calls `state`, and a function of `live` that reads a state are compile errors (`[EFF-06]`), not mistakes at run time.
- **One way to read.** `now()` is an operation of `State`, which both a draw and an action have. In a draw it is the value of this draw; in an action it is the value at that moment, also after a wait. There is no field that could be a stale copy, so a block that was drawn before a change reads the change.
- **The session** is one value: the states that changed, by place, as JSON; what was loaded; the streams that do not listen; the actions that run; and the log. `session.applied(session, change)` is the only way to change it. A change is a value: `Set`, `Loaded`, `Reload`, `Streamed`, `ListenAgain`, `Went`, `Began`, `Finished`, `Forgot`.
- **The runner** keeps the session in one loop, as `ui/flow` keeps the model. The code of each event runs as a flow (`flow.story`): each `set` and `now` is a step that the loop applies to the session as it is, and a call waits in the task of the flow. After each input the loop draws, starts the loads that the draw wants, stops those that it no longer wants, and keeps open the streams that the loads follow.

## The decisions, and what was run against each
1. **Whose state it is.** A state belongs to its component and to the order of the `state` calls in it, as in React. A component is marked with `component(name) { ... }`, because the handler cannot see a function call; the place of a state is the path of names from the address, as `/notes/3/note 3/editor#0`. Two components with the same name in one component are an error; an item of a list puts its key into its name, as `component("note ${note.id}")`. A component that makes another number of states than in the draw before is an error that says to put the state into a component of its own: so a state inside `if` or `for` is said, not mixed up. A component that is not drawn loses its state, and comes back fresh; a change for a state of a component that is gone is dropped, as from a button whose row was deleted while it waited.
   *Run:* the same list without a component per row. With the check, deleting the first row is the error `the component / made 2 states in this draw and 3 in the one before; ...`. Without the check, the second row silently got the question "Delete b?" that the first row had asked. Attaching state to the element around it instead was not built: two sibling parts in one element then share one order, which is the same mix-up.
2. **What `state` is.** A function of the library, `state[T: Encode + Decode](first: T) -> Cell[T] does Parts`, over the operation `Parts.cell() -> String`, which gives the place. `Cell[T]` is `{ place, first }`, with `now()`, `set(x)`, and `change(fn(old) new)`, which is one step, so that nothing comes between reading and writing. An operation with a type parameter is allowed (`[EFF-02]`), but its clause cannot keep a value of that type: *run*, a clause that kept `first` in a variable outside is the error `a value whose type contains T cannot leave this clause`. So the operation would have to turn the value into JSON anyway, and a plain function says that more simply.
3. **A value of any type.** The session holds each state as `Json`, so a state needs `Encode` and `Decode`, which `deriving (Codec)` gives. A test compares a state with `==` after `visit.state_at`, and the log prints it. A state holds no function and no `local` value, which a state should not hold anyway. *Run:* a box that JavaScript holds without its type, `fn unbox[T](boxed: String) -> T`, is the error `[FFI-23]` `foreign code never gets a value of this type parameter`; the language forbids it on purpose. Closures that hide the type cannot give the value back. A place whose JSON does not fit its type is a panic that names the place; it can only come from a mistake of the library.
4. **Named changes.** `state_with(first, apply)` gives a `Named[T, C]`, and `form.send(Title("Tea"))` records the change with its name: `send /new note#0 {"type":"Title","values":["Tea"]}`. The form of a note uses it, with one pure function `draft.edited` that both the form for a new note and the editor use, and that the type checker and a test check without a page.
5. **Events are flows.** A block of `button` is a flow: it may use `Action`, a call is `ask(call)` with `Result[T, Problem[X]]` on its line, as in 0026, and `defer` works. Overlap has two cases, and both are properties of the library, not of the page. A button does not start again while its code runs: it shows as off, and a second press that the page took before it drew again does nothing, because the loop records `Began` for the key of the button and the second flow finds it. A load follows its request (below): when the search box changes, the newer load stops the older one, and an answer for a request that the last draw does not want is dropped by `session.applied`, also if it already came. `busy` and `defer busy.set(false)` of the first sketch are therefore not needed. *Run in headless Chrome:* two clicks on Add in one task sent one call; a list held on its way while another search was typed was cancelled by the page.
6. **Loading and live data.** `load(call)` and `live(call, changes, apply)` ask for data while the component is drawn; the draw gives back what it wants, and the runner does it. A load is done again when its *request* differs from the one that was answered, or after `reload()`. So a load reads `query.now()` and depends on it without a list of dependencies (React's pitfall) and without watching reads: the request is the dependency, exactly. `live` keeps the versions of `std/remote` for each load (`remote.Live`), so the order of answers and changes is handled once, in the library, and `apply` gives `None` when only a new load can say what the value is, as for a search. The value is `Loading`, `Loaded(value)`, or `Failed(problem)`. A server runs the same draws with `screen.first_page`, answers the loads in its own process, writes the HTML and the answers, and the page plays its first draws again with them (`screen.settled`), as in 0023. *Run in headless Chrome:* the script kept 35 of 35 elements, a title typed before the script ran with its focus, and its first call was the stream, not a load.
7. **Parent and child.** Arguments down, functions up: `note_form(on_added: fn(_) refresh())`. A state can be passed down as a `Cell`. The notes app needed nothing more.
8. **Routes.** `routes([route("/", notes_page), route_with("/notes/:id", note_id, note_page)])` is a value; `note_id` is a plain `fn(String) -> Option[i32]`, and `note_page(id: i32)` gets the number. The address is a component around the page, so another note's page starts fresh. `link(label, address)` is an element `a` with `href`; the page goes there without loading, and the back button comes back (`screen.js`, 25 lines). The service answers each address that `routes.has` knows with the first page of that address. A parameter read by the pattern alone (`/notes/:id` with a trait that reads an `i32`) was not built: it needs a trait function without `self`, and says less than one plain function.
9. **Tests** use the page as a person does: `visit.open(app, "/").type_into("Title", "Tea").click("Add")`, with calls answered by a pretend service through `Http`; `halfway(label, answers)` stops the code of a button at a call without an answer; `changes()` lists the log. The cases of `notes_web` are ported, with the same answers made by hand.
10. **Other handlers.** The same components run to HTML text (`screen.written`), to `Html` values for tests, and to lines for a terminal (`screen.lines`, where the text of an element of `Page` is a line). State is then the first values and the loads.

## What it costs
- **Every state needs `Codec`**, and is decoded at each read. For the notes page this is not measurable; a state with a large list read many times per draw would be.
- **Places are numbers in the log**: `/#1` is the list of the page. A name for each state would make the log readable, at the price of a name at every `state`.
- **Behaviour that changed against `notes_web`**: a delete that fails says why in the row of the note, not above the list; several notes can be in edit at once, because each row keeps its own; Add, Save, and Delete load the list and the stats again.
- **The page of one note loads the whole list**, because `Notes` has no operation for one note.
- **What the language lacks**, each built without it:
  - No default values for arguments (`[EXP-08]`), so `button("Add", Main)` always names its kind, and `disabled:` of the sketch is not an argument. A default for parameters at the end: a rule in `[EXP-08]` and the checker, a few hundred lines.
  - A block after a call cannot follow an argument with a name (`[EXP-50]`; *run*: `a block after a call has no name, so it cannot follow an argument with one`), so `button("Add", kind: Main) { }` is not possible. Allowing it: a rule and the parser, small.
  - A module and a function with the same name collide (`[MOD-08]`), so the modules are `components` and `data`, and the functions `component` and `live`.
  - `deriving (Remote)` writes no call that gives its `Result` on the line in a page, so the app writes `notes { ... }` (3 lines). Writing `Notes.call(body)`: a rule in `[PRG-20]` and its code, small.

## Reconsider if
- A page needs state that many components share and that no common parent should own: a named store would then be a component at the top that passes `Cell`s down, or a new idea.
- The JSON of the states shows up in measurements.
- Programs other than pages want state by place, such as a terminal app.
