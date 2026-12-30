import { hash } from "node:crypto";
import { run, size } from "../../shared/rounds.js";

run(() => {
  let bytes = Buffer.from("start");
  for (let round = 0; round < size; round++) bytes = hash("sha256", bytes, "buffer");
  return bytes.toString("hex");
});
