// Checks what `asterion` is started with to debug a program in VS Code (PRG-76).
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import debugging from "../debugging.js";

const place = mkdtempSync(join(tmpdir(), "asterion-debugging-"));
try {
  mkdirSync(join(place, "shop/src"), { recursive: true });
  writeFileSync(join(place, "shop/asterion.toml"), "");
  const file = join(place, "shop/src/main.ast");

  let provider;
  let factory;
  const messages = [];
  class DebugAdapterExecutable {
    constructor(...parts) {
      this.parts = parts;
    }
  }
  const vscode = {
    DebugAdapterExecutable,
    debug: {
      registerDebugConfigurationProvider: (type, given) => assert.equal(type, "asterion") ?? (provider = given),
      registerDebugAdapterDescriptorFactory: (type, given) => assert.equal(type, "asterion") ?? (factory = given),
    },
    window: { showErrorMessage: (message) => messages.push(message) },
    workspace: {},
  };
  debugging.register(vscode, () => "asterion");

  // F5 without a `launch.json` and without an open file.
  assert.equal(provider.resolveDebugConfiguration(undefined, {}), undefined);
  assert.equal(messages.length, 1);

  // F5 in a file of a package.
  const document = { languageId: "asterion", uri: { fsPath: file } };
  vscode.window.activeTextEditor = { document };
  const found = provider.resolveDebugConfiguration(undefined, {});
  assert.deepEqual(found, { name: "Debug", type: "asterion", request: "launch", path: join(place, "shop") });

  // A program that is one file.
  const alone = join(place, "alone.ast");
  document.uri.fsPath = alone;
  assert.equal(provider.resolveDebugConfiguration(undefined, {}).path, alone);

  // `launch.json` says what is debugged.
  const written = { name: "Test", type: "asterion", request: "launch", path: "/shop", test: "total", args: ["a"] };
  assert.deepEqual(provider.resolveDebugConfiguration(undefined, written), written);
  const workspaceFolder = { uri: { fsPath: place } };
  const adapter = factory.createDebugAdapterDescriptor({ configuration: written, workspaceFolder });
  assert.deepEqual(adapter.parts, ["asterion", ["debug", "--dap", "--test", "total", "/shop"], { cwd: place }]);
} finally {
  rmSync(place, { recursive: true });
}
console.log("ok debugging");
