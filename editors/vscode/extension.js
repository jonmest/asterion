// Starts `asterion lsp` for `.ast` files, connects VS Code to it, and debugs programs.
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");
const debugging = require("./debugging.js");
const program = require("./program.js");

let client;

/** The setting, which names `asterion` unless somebody changed it. */
function setting() {
  return vscode.workspace.getConfiguration("asterion").get("server.path");
}

/** The program to start. If it is nowhere, its name, so that what fails names it. */
function command() {
  return program.find(setting()) || setting() || "asterion";
}

function activate(context) {
  context.subscriptions.push(...debugging.register(vscode, command));
  if (!program.find(setting())) {
    // Not waited for: the extension is ready, also while nobody answers.
    program.missing(vscode, setting());
    return undefined;
  }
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
