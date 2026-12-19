// Starts `asterion lsp` for `.ast` files and connects VS Code to it.
const { workspace, window } = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

function activate(context) {
  // `asterion` on the PATH, unless the setting names another program.
  const command = workspace.getConfiguration("asterion").get("server.path") || "asterion";
  const server = { command, args: ["lsp"] };
  const options = {
    documentSelector: [{ scheme: "file", language: "asterion" }],
    outputChannel: window.createOutputChannel("Asterion"),
  };
  client = new LanguageClient("asterion", "Asterion", server, options);
  context.subscriptions.push(client);
  return client.start();
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
