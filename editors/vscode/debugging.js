// Debugs programs with `asterion debug --dap`, which starts gdb.
const { existsSync } = require("node:fs");
const { dirname, join } = require("node:path");

/** The package of a file: the nearest folder above it with `asterion.toml`, or else the file. */
function packageOf(file) {
  for (let folder = dirname(file); ; folder = dirname(folder)) {
    if (existsSync(join(folder, "asterion.toml"))) return folder;
    if (folder === dirname(folder)) return file;
  }
}

/**
 * What is debugged: a configuration of `launch.json` with what it leaves out. Without a
 * `launch.json`, VS Code gives an empty one, and the program of the open file is meant.
 */
function complete(configuration, { file, folder }) {
  const path = configuration.path || (file ? packageOf(file) : folder);
  if (!path) return undefined;
  return { name: "Debug", type: "asterion", request: "launch", ...configuration, path };
}

/** The arguments of `asterion` for a configuration. The debugger itself gets those of the program. */
function argumentsFor(configuration) {
  const test = configuration.test ? ["--test", configuration.test] : [];
  return ["debug", "--dap", ...test, configuration.path];
}

/** Tells VS Code how to debug. `command` gives the `asterion` to start. */
function register(vscode, command) {
  const { debug, window, workspace } = vscode;
  const provider = {
    resolveDebugConfiguration(folder, configuration) {
      const document = window.activeTextEditor?.document;
      const file = document?.languageId === "asterion" ? document.uri.fsPath : undefined;
      const place = folder || workspace.workspaceFolders?.[0];
      const completed = complete(configuration, { file, folder: place?.uri.fsPath });
      if (!completed) window.showErrorMessage("Open a file of the program to debug it.");
      return completed;
    },
  };
  const factory = {
    createDebugAdapterDescriptor(session) {
      const cwd = session.workspaceFolder?.uri.fsPath;
      const options = cwd ? { cwd } : undefined;
      return new vscode.DebugAdapterExecutable(command(), argumentsFor(session.configuration), options);
    },
  };
  return [
    debug.registerDebugConfigurationProvider("asterion", provider),
    debug.registerDebugAdapterDescriptorFactory("asterion", factory),
  ];
}

module.exports = { argumentsFor, complete, register };
