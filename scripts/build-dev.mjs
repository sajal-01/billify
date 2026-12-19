// Development-channel build: sets BILLIFY_BUILD_CHANNEL=dev and merges the
// dev-only updater config that allows a local non-HTTPS test endpoint.
import { spawnSync } from "node:child_process";
import path from "node:path";
import process from "node:process";

const env = { ...process.env, BILLIFY_BUILD_CHANNEL: "dev" };
const cli = path.resolve("node_modules/@tauri-apps/cli/tauri.js");
const args = [
  cli,
  "build",
  "--config",
  "src-tauri/tauri.dev.conf.json",
  ...process.argv.slice(2),
];
const result = spawnSync(process.execPath, args, {
  stdio: "inherit",
  env,
});
process.exit(result.status ?? 1);
