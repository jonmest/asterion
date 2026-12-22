// Starts `asterion lsp` for `.ast` files, connects VS Code to it, and debugs programs.
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");
const debugging = require("./debugging.js");

let client;

/** `asterion` on the PATH, unless the setting names another program. */
function command() {
  return vscode.workspace.getConfiguration("asterion").get("server.path") || "asterion";
}

function activate(context) {
  context.subscriptions.push(...debugging.register(vscode, command));
  const server = { command: command(), args: ["lsp"] };
  const options = {
    documentSelector: [{ scheme: "file", language: "asterion" }],
    outputChannel: vscode.window.createOutputChannel("Asterion"),
  };
  client = new LanguageClient("asterion", "Asterion", server, options);
  context.subscriptions.push(client);
  return client.start();
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
