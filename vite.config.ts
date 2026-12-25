import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { resolveAppEnv } from "./scripts/app-env.mjs";
import tailwindcss from "@tailwindcss/vite";
const host = process.env.TAURI_DEV_HOST;

const publicRoot = fileURLToPath(new URL("./public/", import.meta.url));
const releasePublicAssets = [
  "font-licenses.txt",
  "gintee-icon.png",
  "startup-splash.css",
  "startup-splash.js",
  "logo/gintee-splash.svg",
  "logo/gintee-light-bg.png",
  "logo/gintee-light-nobg.png",
  "logo/gintee-dark-bg.png",
  "logo/gintee-dark-nobg.png",
];

export default defineConfig(({ command, isPreview }) => {
  const appEnv = resolveAppEnv(
    command === "serve" && !isPreview ? "development" : "production",
  );
  if (command === "serve" && !isPreview && appEnv !== "development") {
    throw new Error("The development server requires APP_ENV=development.");
  }
  if (
    command === "build" &&
    appEnv !== "development" &&
    process.env.NODE_ENV !== "production"
  ) {
    throw new Error(
      "Production and release builds require NODE_ENV=production.",
    );
  }
  return {
    define: {
      __APP_ENV__: JSON.stringify(appEnv),
      __BILLIFY_DEV__: JSON.stringify(appEnv === "development"),
    },
    build: {
      sourcemap: false,
      emptyOutDir: true,
      copyPublicDir: appEnv !== "release",
      reportCompressedSize: appEnv !== "release",
      rolldownOptions: {
        output: {
          codeSplitting: {
            // Keep the shared runtime separate without preloading lazy vendors.
            includeDependenciesRecursively: false,
            groups: [
              {
                name: "react-runtime",
                test: /node_modules[\\/](react|react-dom|react-router|scheduler)[\\/]/,
              },
            ],
          },
        },
      },
    },
    plugins: [
      react(),
      tailwindcss(),
      appEnv === "release" && {
        name: "gintee-release-public-assets",
        apply: "build",
        generateBundle() {
          for (const fileName of releasePublicAssets) {
            this.emitFile({
              type: "asset",
              fileName,
              source: readFileSync(join(publicRoot, fileName)),
            });
          }
        },
      },
    ],
    resolve: {
      alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
    },

    // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
    //
    // 1. prevent Vite from obscuring rust errors
    clearScreen: false,
    // 2. tauri expects a fixed port, fail if that port is not available
    server: {
      port: 1420,
      strictPort: true,
      host: host || false,
      hmr: host
        ? {
            protocol: "ws",
            host,
            port: 1421,
          }
        : undefined,
      watch: {
        // 3. tell Vite to ignore watching `src-tauri`
        ignored: ["**/src-tauri/**"],
      },
    },
  };
});
