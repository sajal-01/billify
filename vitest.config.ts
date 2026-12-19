import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  define: {
    __BILLIFY_DEV__: JSON.stringify(
      process.env.BILLIFY_BUILD_CHANNEL === "dev",
    ),
  },
  plugins: [react()],
  resolve: {
    alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
  },
  test: {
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
