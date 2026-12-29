// Checks which `asterion` the extension starts, and what it says without one.
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import program from "../program.js";

const place = mkdtempSync(join(tmpdir(), "asterion-program-"));
try {
  const home = join(place, "home");
  const first = join(place, "first");
  const second = join(place, "second");
  const make = (folder, mode = 0o755) => {
    mkdirSync(folder, { recursive: true });
    writeFileSync(join(folder, "asterion"), "", { mode });
    return join(folder, "asterion");
  };
  const path = `${first}::${second}`;
  assert.equal(program.find("asterion", { path, home }), undefined);

  // An editor that was started from a menu does not have the folder of `install.sh` in its PATH.
  const installed = make(join(home, ".local/bin"));
  assert.equal(program.find("asterion", { path, home }), installed);
  assert.equal(program.find("", { path, home }), installed);

  // PATH comes first, and a file that cannot run is no program.
  make(first, 0o644);
  const inPath = make(second);
  assert.equal(program.find("asterion", { path, home }), inPath);

  // A setting with a folder is that file or nothing.
  assert.equal(program.find(installed, { path, home }), installed);
  assert.equal(program.find("/not/there/asterion", { path, home }), undefined);
  assert.equal(program.find(home, { path, home }), undefined);

  const did = [];
  const vscode = {
    Uri: { parse: (text) => text },
    commands: { executeCommand: async (...parts) => did.push(parts.join(" ")) },
    env: { openExternal: async (address) => did.push(address) },
    window: { showErrorMessage: async (message, ...choices) => (did.push(message), choices[choices.length - 1]) },
  };
  await program.missing(vscode, "asterion");
  assert.match(did[0], /^Asterion is not installed/);
  assert.equal(did[1], "workbench.action.openSettings asterion.server.path");
  await program.missing(vscode, "/other/asterion");
  assert.match(did[2], /^`\/other\/asterion` is no program/);
} finally {
  rmSync(place, { recursive: true });
}
console.log("ok program");
