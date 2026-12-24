import { readFileSync } from "node:fs";
import process from "node:process";
import { URL } from "node:url";
import { parseEnv } from "node:util";

const root = new URL("../", import.meta.url);

function fileAppEnv(name) {
  try {
    return parseEnv(readFileSync(new URL(name, root), "utf8")).APP_ENV;
  } catch (error) {
    if (error.code === "ENOENT") return undefined;
    throw error;
  }
}

export function resolveAppEnv(
  fallback = "production",
  explicit = process.env.APP_ENV,
) {
  const value =
    explicit ?? fileAppEnv(".env.local") ?? fileAppEnv(".env") ?? fallback;
  if (
    value !== "development" &&
    value !== "production" &&
    value !== "release"
  ) {
    throw new Error("APP_ENV must be development, production, or release.");
  }
  return value;
}
