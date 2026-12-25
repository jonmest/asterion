# Asterion for VS Code

Syntax highlighting, the messages of the compiler while you type with fixes for them, names with their imports, renaming, and debugging for Asterion (`.ast`) files. [What the editor does](https://github.com/jonmest/asterion/blob/main/docs/7-tools.md#in-your-editor) shows it.

## Install

Each [release](https://github.com/jonmest/asterion/releases) of Asterion has the extension as a file:

```bash
curl -fsSLO https://github.com/jonmest/asterion/releases/latest/download/asterion-vscode.vsix
code --install-extension asterion-vscode.vsix
```

It starts the `asterion` that is in your PATH, in `~/.local/bin`, or in `~/.cargo/bin`. The setting `asterion.server.path` names another one. Without any, there are colors and nothing else, and a message says so. [Install](https://github.com/jonmest/asterion/blob/main/docs/0-start.md#1-install) says how to get it. Take both from the same release.

## Debugging

Click left of a line number to set a breakpoint, and press F5. That needs gdb 14 or later, and nothing else. It debugs the program of the open file. To give arguments or to debug a test, write a `.vscode/launch.json`:

```json
{
  "version": "0.2.0",
  "configurations": [
    {
      "name": "Shop",
      "type": "asterion",
      "request": "launch",
      "path": "${workspaceFolder}",
      "args": ["--port", "8080"]
    },
    {
      "name": "One test",
      "type": "asterion",
      "request": "launch",
      "path": "${workspaceFolder}",
      "test": "the total of an order"
    }
  ]
}
```

`path` is the folder of the package or a file. In the debug console, `tasks` lists the tasks of the program, `task 3` goes to one, and a text such as `order.lines` shows a value. What a program prints is there as well; it cannot read input.

The extension runs `asterion debug --dap <path>`, which speaks the Debug Adapter Protocol, so other editors can do the same.

## Reuse in other tools

`syntaxes/asterion.tmLanguage.json` is a standard TextMate grammar and also works with Shiki, Sublime Text, JetBrains IDEs (TextMate Bundles), and documentation generators.

## Work on the Extension

In a copy of the repository, `just dist-extension` tests and packs it into `compiler/target/dist-extension/asterion-vscode.vsix`. To use the files as they are:

```bash
npm --prefix editors/vscode ci
ln -s "$(pwd)/editors/vscode" ~/.vscode/extensions/asterion-0.1.0
```

`npm --prefix editors/vscode test` also checks the colors.
