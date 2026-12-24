// Compatibility entry point for callers of the old development build script.
import { spawnSync } from "node:child_process";
import path from "node:path";
import process from "node:process";

const cli = path.resolve("scripts/build-app.mjs");
const args = [
  cli,
  "development",
  "desktop",
  ...process.argv.slice(2),
];
const result = spawnSync(process.execPath, args, {
  stdio: "inherit",
});
process.exit(result.status ?? 1);
