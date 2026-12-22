# Asterion for VS Code

Syntax highlighting, the messages of the compiler while you type with fixes for them, names with their imports, renaming, and debugging for Asterion (`.ast`) files. [What the editor does](../../docs/7-tools.md#in-your-editor) shows it.

## Local installation

Symlink or copy this directory into your VS Code extensions folder:

```bash
npm --prefix editors/vscode ci
ln -s "$(pwd)/editors/vscode" ~/.vscode/extensions/asterion-0.1.0
```

Reload VS Code (`Developer: Reload Window`). Any `.ast` file will now use Asterion highlighting.

## Packaging as a `.vsix`

```bash
just dist-extension
code --install-extension compiler/target/dist-extension/asterion-vscode.vsix
```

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
