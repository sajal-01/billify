import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { resolveAppEnv } from "./scripts/app-env.mjs";
import { gzipPdfFonts, pdfMakeShims } from "./scripts/vite-pdf.ts";
import tailwindcss from "@tailwindcss/vite";
const host = process.env.TAURI_DEV_HOST;

const releaseFileLimit = 500_000;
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
              {
                name: "pdf-fontkit",
                test: /node_modules[\\/]fontkit[\\/]/,
                includeDependenciesRecursively: true,
                priority: 2,
              },
              {
                name: "pdf-kit",
                test: /node_modules[\\/]pdfkit[\\/]/,
                includeDependenciesRecursively: true,
                priority: 1,
              },
            ],
          },
        },
      },
    },
    optimizeDeps: {
      include: ["pdfmake/src/base.js", "pdfmake/src/OutputDocument.js"],
      rolldownOptions: { plugins: [pdfMakeShims()] },
    },
    plugins: [
      react(),
      pdfMakeShims(),
      gzipPdfFonts(),
      tailwindcss(),
      appEnv === "release" && {
        name: "gintee-release-assets",
        apply: "build",
        generateBundle: {
          order: "post",
          handler(_options, bundle) {
            const sizes = Object.values(bundle).map((file) => {
              const data = file.type === "chunk" ? file.code : file.source;
              return [file.fileName, Buffer.byteLength(data)] as const;
            });
            for (const fileName of releasePublicAssets) {
              const source = readFileSync(join(publicRoot, fileName));
              sizes.push([fileName, source.byteLength]);
              this.emitFile({ type: "asset", fileName, source });
            }
            const oversized = sizes.filter(
              ([, size]) => size > releaseFileLimit,
            );
            if (oversized.length) {
              this.error(
                `Release files exceed the ${releaseFileLimit}-byte limit:\n${oversized.map(([name, size]) => `  ${name}: ${size} bytes`).join("\n")}`,
              );
            }
          },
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
