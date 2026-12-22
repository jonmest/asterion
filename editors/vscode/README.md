# Asterion for VS Code

Syntax highlighting and language configuration for Asterion (`.ast`) files.

## Local installation

Symlink or copy this directory into your VS Code extensions folder:

```bash
npm --prefix editors/vscode ci
ln -s "$(pwd)/editors/vscode" ~/.vscode/extensions/asterion-0.1.0
```

Reload VS Code (`Developer: Reload Window`). Any `.ast` file will now use Asterion highlighting.

## Packaging as a `.vsix`

```bash
cd editors/vscode
npm ci
npx @vscode/vsce@4.1.1 package --skip-license --allow-missing-repository
code --install-extension asterion-0.1.0.vsix
```

## Reuse in other tools

`syntaxes/asterion.tmLanguage.json` is a standard TextMate grammar and also works with Shiki, Sublime Text, JetBrains IDEs (TextMate Bundles), and documentation generators.
