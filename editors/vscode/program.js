// Finds the `asterion` program that the extension starts.
const { accessSync, constants, statSync } = require("node:fs");
const { homedir } = require("node:os");
const { delimiter, join } = require("node:path");

const HELP = "https://github.com/jonmest/asterion/blob/main/docs/0-start.md#1-install";

function runs(file) {
  try {
    accessSync(file, constants.X_OK);
    return statSync(file).isFile();
  } catch {
    return false;
  }
}

/**
 * What to start for the setting `asterion.server.path`. An `asterion` without a folder is looked for in PATH, and
 * then where `install.sh` and Cargo put it, because an editor that was not started in a terminal often has a
 * shorter PATH. `undefined` if it is nowhere.
 */
function find(setting, { path = process.env.PATH || "", home = homedir() } = {}) {
  const wanted = setting || "asterion";
  if (wanted.includes("/")) return runs(wanted) ? wanted : undefined;
  const folders = path.split(delimiter).filter((folder) => folder !== "");
  const places = [...folders, join(home, ".local/bin"), join(home, ".cargo/bin")];
  return places.map((folder) => join(folder, wanted)).find(runs);
}

/** Says that there is no program, and offers what helps. */
async function missing(vscode, setting) {
  const { commands, env, window, Uri } = vscode;
  const text = setting && setting !== "asterion" ? `\`${setting}\` is no program that runs here` : "Asterion is not installed";
  const choice = await window.showErrorMessage(
    `${text}, so there are colors and nothing else. Load the window again after a change.`,
    "How to Install",
    "Open the Setting",
  );
  if (choice === "How to Install") await env.openExternal(Uri.parse(HELP));
  if (choice === "Open the Setting") {
    await commands.executeCommand("workbench.action.openSettings", "asterion.server.path");
  }
}

module.exports = { find, missing };
