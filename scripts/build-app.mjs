import { spawnSync } from "node:child_process";
import process from "node:process";
import { URL, fileURLToPath } from "node:url";
import { resolveAppEnv } from "./app-env.mjs";

const [profile, platform, ...args] = process.argv.slice(2);
const appEnv = resolveAppEnv("production", profile);
if (!profile || !["web", "desktop", "android"].includes(platform)) {
  throw new Error(
    "Usage: node scripts/build-app.mjs <APP_ENV> <web|desktop|android> [arguments]",
  );
}
const env = {
  ...process.env,
  APP_ENV: appEnv,
  NODE_ENV: "production",
};
const runner =
  platform === "web" ? "../node_modules/vite/bin/vite.js" : "./tauri-cli.mjs";
const command = platform === "android" ? ["android", "build"] : ["build"];
const result = spawnSync(
  process.execPath,
  [fileURLToPath(new URL(runner, import.meta.url)), ...command, ...args],
  {
    cwd: fileURLToPath(new URL("../", import.meta.url)),
    env,
    stdio: "inherit",
  },
);
if (result.error) throw result.error;
process.exitCode = result.status ?? 1;
