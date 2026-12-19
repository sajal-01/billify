// Wrapper for `npm run tauri ...`. `npm run tauri dev` always sets the dev
// build channel unless the caller already chose one. `npm run tauri build`
// leaves the channel unset (production, fail safe) or respects the caller.
// Invokes the local Tauri CLI directly instead of going through npx.
import { spawnSync } from "node:child_process";
import { URL, fileURLToPath } from "node:url";
import console from "node:console";
import path from "node:path";
import process from "node:process";

const args = process.argv.slice(2);
const env = { ...process.env };
if (args[0] === "dev" && !env.BILLIFY_BUILD_CHANNEL) {
  env.BILLIFY_BUILD_CHANNEL = "dev";
}
// Windows desktop builds must not silently omit the native runtime.
if (process.platform === "win32" && ["dev", "build"].includes(args[0])) {
  const targetIndex = args.findIndex((arg) => arg === "--target" || arg === "-t");
  const target = targetIndex < 0
    ? (args.find((arg) => arg.startsWith("--target="))?.slice(9) ?? env.CARGO_BUILD_TARGET)
    : args[targetIndex + 1];
  if (target ? target.startsWith("x86_64-pc-windows-") : process.arch === "x64") {
    const stage = spawnSync("powershell.exe", [
      "-NoProfile", "-NonInteractive", "-File",
      fileURLToPath(new URL("./stage-litert-windows.ps1", import.meta.url)),
    ], { stdio: "inherit" });
    if (stage.status !== 0) {
      console.error("Could not stage the pinned Wally runtime.", stage.error ?? "");
      process.exit(stage.status ?? 1);
    }
    args.splice(1, 0, "--config", JSON.stringify({ bundle: { resources: {
      "native/litert/litert-lm.dll": "native/litert/litert-lm.dll",
      "native/litert/LICENSE-LiteRT-LM.txt": "native/litert/LICENSE-LiteRT-LM.txt",
    } } }));
  }
}
const cli = path.resolve("node_modules/@tauri-apps/cli/tauri.js");
const result = spawnSync(process.execPath, [cli, ...args], {
  stdio: "inherit",
  env,
});
process.exit(result.status ?? 1);
