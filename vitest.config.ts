import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";
import { gzipPdfFonts, pdfMakeShims } from "./scripts/vite-pdf.ts";

export default defineConfig({
  define: {
    __APP_ENV__: JSON.stringify("production"),
  },
  plugins: [react(), pdfMakeShims("node"), gzipPdfFonts()],
  resolve: {
    alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
  },
  test: {
    server: { deps: { inline: ["pdfmake"] } },
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    include: ["src/**/*.{test,spec}.{ts,tsx}"],
    clearMocks: true,
    // The document editors and full-app integration tests render heavy trees;
    // a 5 s default is too tight when the suite runs in parallel on Windows.
    testTimeout: 20_000,
    hookTimeout: 20_000,
  },
});
