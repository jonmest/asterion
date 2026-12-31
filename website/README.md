# The website

One page about the language, with a tour whose programs people can change and run. Nothing of it needs a server: the compiler runs in the page, as WebAssembly.

```sh
just install
just website
python3 -m http.server --directory website/dist 4173
```

The build writes `website/dist`, which any host for static files can serve. It should send `engine.wasm` as `application/wasm` and compress it: 6.7 MB are then about 2.2 MB. The page loads it only when somebody first touches a program.

GitHub builds it for each pull request, and publishes it from `main` (`.github/workflows/website.yml`). The build runs every program and every change that the page suggests, so if one of them does something else than the page says, nothing is published and the website stays as it was.

| Path | Content |
|---|---|
| `tour.mjs`, `tour/` | The text of the tour, and its programs |
| `service/` | The program at the top of the page, which is native, with its test |
| `command/` | The command in the section about the library, which the build runs for its output |
| `src/page.mjs`, `src/style.css` | Everything around the tour, and how it looks |
| `src/tour.js`, `src/engine.js` | What makes the programs run in the page |
| `src/logo.svg`, `src/favicon.ico` | The logo, and the icon for the tab of a browser, which is drawn for each size. An SVG would be blurred there, because Chrome draws it with 32 pixels and shrinks it |
| `src/divider.svg` | The three stars between two sections |
| `engine/` | The compiler for the page, in a Cargo workspace of its own |
| `fonts/` | Libre Caslon and IBM Plex Mono, with their licenses |

The build runs each program of the tour, and each change that the tour proposes, and fails if the compiler answers anything else than `tour.mjs` expects. It also runs the test of `service/` with the installed `asterion`, and checks that each link into `docs/` leads to a heading. So a change of the language that breaks the page is found there.
