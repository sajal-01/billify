export type AppEnv = "development" | "production" | "release";
export function resolveAppEnv(fallback?: AppEnv, explicit?: string): AppEnv;
