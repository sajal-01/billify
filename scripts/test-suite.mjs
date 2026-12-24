// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { spawnSync } from "node:child_process";
import console from "node:console";
import { closeSync, mkdirSync, openSync, writeSync } from "node:fs";
import process from "node:process";
import { fileURLToPath, URL } from "node:url";

const root = new URL("../", import.meta.url);
const rustRoot = new URL("src-tauri/", root);
const logDir = new URL("tests/", root);

const usage = `Usage:
  npm run test:release
  npm run test:patch
  npm run test:fix -- web <file-or-directory> [test-name-pattern]
  npm run test:fix -- rust <integration-test-target> [test-name-substring]
  npm run test:fix -- rust-lib <test-name-substring>

Reports: tests/test-<profile>-<UTC timestamp>-<pid>.log`;

function npmStep(label, ...args) {
  // Invoke npm's JS entry point rather than running npm.cmd through a shell.
  return {
    label,
    command: process.execPath,
    args: [process.env.npm_execpath, ...args],
    display: ["npm", ...args],
  };
}

function webStep(...filters) {
  const args = [
    "run",
    "--no-file-parallelism",
    "--maxWorkers=1",
    "--maxConcurrency=1",
    "--silent=passed-only",
    ...filters,
  ];
  return {
    label: filters.length ? "Focused Vitest tests" : "Vitest suite",
    command: process.execPath,
    args: [
      fileURLToPath(new URL("node_modules/vitest/vitest.mjs", root)),
      ...args,
    ],
    display: ["vitest", ...args],
  };
}

function cargoStep(label, args, env) {
  return { label, command: "cargo", args, cwd: rustRoot, env };
}

function cargoTest(label, args, env, ...filters) {
  return cargoStep(
    label,
    [
      "test",
      "--locked",
      "--jobs",
      "1",
      "--no-fail-fast",
      ...args,
      "--",
      "--test-threads=1",
      ...filters,
    ],
    env,
  );
}

function plan(profile, args) {
  if (profile === "fix") {
    const [target, selection, name] = args;
    if (
      !selection?.trim() ||
      selection.startsWith("-") ||
      args.length > 3 ||
      name === ""
    )
      return null;
    if (target === "web") {
      return [
        webStep(selection, ...(name ? [`--testNamePattern=${name}`] : [])),
      ];
    }
    if (
      target === "rust" &&
      /^[\w-]+$/.test(selection) &&
      !name?.startsWith("-")
    ) {
      return [
        cargoTest(
          `Rust integration test: ${selection}`,
          ["--test", selection],
          undefined,
          ...(name ? [name] : []),
        ),
      ];
    }
    if (target === "rust-lib" && args.length === 2) {
      return [
        cargoTest(
          "Focused Rust library tests",
          ["--lib"],
          undefined,
          selection,
        ),
      ];
    }
    return null;
  }

  if (args.length || !["release", "patch"].includes(profile)) return null;
  if (!process.env.npm_execpath) {
    throw new Error(
      "Start the release or patch profile with npm run so npm's entry point is available.",
    );
  }

  const shared = [
    npmStep("TypeScript typecheck", "run", "typecheck"),
    npmStep("ESLint", "run", "lint"),
    webStep(),
  ];
  const rustFormat = cargoStep("Rust formatting", ["fmt", "--all", "--check"]);
  const rustTests = cargoTest("Rust workspace tests", ["--workspace"]);
  if (profile === "patch") return [...shared, rustFormat, rustTests];

  return [
    npmStep("Clean dependency install", "ci"),
    ...shared,
    npmStep("Production web build", "run", "build:production:web"),
    npmStep("Release web build", "run", "build:release:web"),
    rustFormat,
    cargoStep("Workspace Clippy", [
      "clippy",
      "--workspace",
      "--all-targets",
      "--locked",
      "--jobs",
      "1",
      "--",
      "-D",
      "warnings",
    ]),
    rustTests,
    cargoTest(
      "Release IPC on preview update feed",
      ["--lib"],
      { APP_ENV: "release", BILLIFY_BUILD_CHANNEL: "dev" },
      "runtime_command_bindings_match_app_profile",
    ),
  ];
}

function run(profile, steps) {
  mkdirSync(logDir, { recursive: true });
  const started = new Date();
  const timestamp = started
    .toISOString()
    .replaceAll(":", "-")
    .replace(".", "-");
  const logPath = fileURLToPath(
    new URL(`test-${profile}-${timestamp}-${process.pid}.log`, logDir),
  );
  const log = openSync(logPath, "ax");
  const write = (line) => writeSync(log, `${line}\n`);
  const display = (line) => {
    console.log(line);
    write(line);
  };

  try {
    display(
      `Gintee ${profile} validation started ${started.toISOString()}\nLog: ${logPath}`,
    );
    const results = [];
    for (const [index, step] of steps.entries()) {
      display(`[${index + 1}/${steps.length}] ${step.label}`);
      const command = step.display ?? [step.command, ...step.args];
      write(`  ${command.map((arg) => JSON.stringify(arg)).join(" ")}`);
      const start = Date.now();
      const result = spawnSync(step.command, step.args, {
        cwd: step.cwd ?? root,
        env: {
          ...process.env,
          CI: "true",
          FORCE_COLOR: "0",
          CARGO_TERM_COLOR: "never",
          ...step.env,
        },
        stdio: ["ignore", log, log],
        windowsHide: true,
      });
      const elapsed = `${((Date.now() - start) / 1000).toFixed(1)}s`;
      const passed = result.status === 0 && !result.error;
      const outcome = passed
        ? "PASS"
        : `FAIL (${result.error?.code ?? result.signal ?? `exit ${result.status}`})`;
      if (result.error) write(`\nLaunch error: ${result.error.message}`);
      write(`\n${outcome} — ${step.label} (${elapsed})\n`);
      results.push({ label: step.label, outcome, elapsed, passed });
    }

    const failed = results.filter((result) => !result.passed).length;
    display(
      `\nResults: ${results.length - failed} passed, ${failed} failed (${((Date.now() - started.getTime()) / 1000).toFixed(1)}s)`,
    );
    for (const { label, outcome, elapsed } of results)
      display(`  ${outcome} — ${label} (${elapsed})`);
    display(`Full output and failure reports: ${logPath}`);
    return failed ? 1 : 0;
  } finally {
    closeSync(log);
  }
}

const [profile, ...args] = process.argv.slice(2);
if (profile === "--help" || args[0] === "--help") {
  console.log(usage);
} else {
  try {
    const steps = plan(profile, args);
    if (steps) {
      process.exitCode = run(profile, steps);
    } else {
      console.error(usage);
      process.exitCode = 2;
    }
  } catch (error) {
    console.error(error);
    process.exitCode = 1;
  }
}
