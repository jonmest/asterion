// Starts the notes service of the native target where `notes_page.mjs` starts `dist/main.js`: the
// script runs this file with Node, with the arguments and variables of the service. The service is
// the file in NATIVE_SERVICE. Each process number goes into the file NATIVE_PIDS, so that the test
// ends a service that this file left, when the script ends this file with SIGKILL.
import { spawn } from "node:child_process";
import { appendFileSync } from "node:fs";

// Pipes and not the outputs of this file: a service that outlives this file holds no output of the
// script open, so that the script can end.
const service = spawn(process.env.NATIVE_SERVICE, process.argv.slice(2), { stdio: ["ignore", "pipe", "pipe"] });
service.stdout.pipe(process.stdout);
service.stderr.pipe(process.stderr);
appendFileSync(process.env.NATIVE_PIDS, `${service.pid}\n`);
for (const signal of ["SIGTERM", "SIGINT"]) process.on(signal, () => service.kill(signal));
service.on("exit", (code) => process.exit(code ?? 1));
