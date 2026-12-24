// Resolve the app profile once so Cargo and Vite inherit the same value.
import { spawnSync } from "node:child_process";
import { URL, fileURLToPath } from "node:url";
import console from "node:console";
import path from "node:path";
import process from "node:process";
import { resolveAppEnv } from "./app-env.mjs";

const args = process.argv.slice(2);
const mobile = args[0] === "android" || args[0] === "ios";
const operation = args[mobile ? 1 : 0];
const isDev = operation === "dev";
const isBuild = operation === "build";
const env = { ...process.env };
if (isDev || isBuild) {
  env.APP_ENV = resolveAppEnv(isDev ? "development" : "production");
  const development = env.APP_ENV === "development";
  env.BILLIFY_BUILD_CHANNEL ||= development ? "dev" : "production";
  if (
    !development &&
    (isDev ||
      args.includes("--debug") ||
      args.includes("-d") ||
      args.some((arg) => /\bdevtools\b/.test(arg)))
  ) {
    throw new Error(
      "Development servers, debug packaging and WebView devtools require APP_ENV=development.",
    );
  }
  if (!mobile && isBuild && development) {
    args.splice(1, 0, "--config", "src-tauri/tauri.dev.conf.json");
  }
  if (
    process.platform === "win32" &&
    !mobile &&
    isBuild &&
    env.APP_ENV === "release"
  ) {
    args.splice(1, 0, "--config", "src-tauri/tauri.release.conf.json");
  }
}
// Windows desktop builds must not silently omit the native runtime.
if (process.platform === "win32" && ["dev", "build"].includes(args[0])) {
  const targetIndex = args.findIndex(
    (arg) => arg === "--target" || arg === "-t",
  );
  const target =
    targetIndex < 0
      ? (args.find((arg) => arg.startsWith("--target="))?.slice(9) ??
        env.CARGO_BUILD_TARGET)
      : args[targetIndex + 1];
  if (
    target ? target.startsWith("x86_64-pc-windows-") : process.arch === "x64"
  ) {
    const stage = spawnSync(
      "powershell.exe",
      [
        "-NoProfile",
        "-NonInteractive",
        "-File",
        fileURLToPath(new URL("./stage-litert-windows.ps1", import.meta.url)),
      ],
      { stdio: "inherit" },
    );
    if (stage.status !== 0) {
      console.error(
        "Could not stage the pinned Wally runtime.",
        stage.error ?? "",
      );
      process.exit(stage.status ?? 1);
    }
    args.splice(
      1,
      0,
      "--config",
      JSON.stringify({
        bundle: {
          resources: {
            "native/litert/litert-lm.dll": "native/litert/litert-lm.dll",
            "native/litert/LICENSE-LiteRT-LM.txt":
              "native/litert/LICENSE-LiteRT-LM.txt",
          },
        },
      }),
    );
  }
}
if (
  args[0] === "android" &&
  ["dev", "build"].includes(args[1]) &&
  (args[1] === "dev" ||
    args.includes("--debug") ||
    args.includes("-d") ||
    env.GINTEE_ANDROID_DISTRIBUTION === "sideload")
) {
  const stage = spawnSync(
    process.platform === "win32" ? "python" : "python3",
    [fileURLToPath(new URL("./stage-litert-android.py", import.meta.url))],
    { stdio: "inherit" },
  );
  if (stage.status !== 0) {
    console.error(
      "Could not stage the pinned Android Wally runtime.",
      stage.error ?? "",
    );
    process.exit(stage.status ?? 1);
  }
}
const cli = path.resolve("node_modules/@tauri-apps/cli/tauri.js");
const result = spawnSync(process.execPath, [cli, ...args], {
  stdio: "inherit",
  env,
});
process.exit(result.status ?? 1);
