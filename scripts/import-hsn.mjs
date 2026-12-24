// Rebuild the read-only reference database embedded in the native app.
import { log } from "node:console";
import {
  mkdtempSync,
  readFileSync,
  readdirSync,
  renameSync,
  rmSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { fileURLToPath, URL } from "node:url";

const source = fileURLToPath(new URL("../data/hsn/", import.meta.url));
const output = fileURLToPath(
  new URL("../src-tauri/hsn-reference.sqlite3", import.meta.url),
);
const temporary = mkdtempSync(join(dirname(output), ".hsn-import-"));
const draft = join(temporary, "reference.sqlite3");
const files = readdirSync(source)
  .filter((file) => file.endsWith(".json"))
  .sort();
const text = (value) => (typeof value === "number" ? `${value}%` : value);

try {
  const db = new DatabaseSync(draft);
  let count = 0;
  try {
    db.exec(`
      PRAGMA user_version = 1;
      CREATE TABLE hsn_reference (
        code TEXT PRIMARY KEY NOT NULL,
        description TEXT NOT NULL,
        old_rate TEXT NOT NULL,
        new_rate TEXT NOT NULL,
        rate_list TEXT NOT NULL,
        source_file TEXT NOT NULL
      ) STRICT, WITHOUT ROWID;
      BEGIN;
    `);
    const insert = db.prepare(
      "INSERT INTO hsn_reference VALUES (?, ?, ?, ?, ?, ?)",
    );
    for (const file of files) {
      let contents = readFileSync(join(source, file), "utf8").replace(
        /^\uFEFF/,
        "",
      );
      // The supplied chapter 21 ends with a Markdown citation and editorial note.
      if (file.startsWith("21 HSN Section_")) {
        contents = contents.replace(
          /\r?\n```\[cite: 21\]\s+All 21 files are now processed![\s\S]*$/,
          "",
        );
      }
      const rows = JSON.parse(contents);
      if (!Array.isArray(rows) || !rows.length)
        throw new Error(`${file}: expected a non-empty JSON array`);
      for (const [index, row] of rows.entries()) {
        const rawCode = String(row.hsn ?? row.HSN);
        const code = rawCode.padStart(4, "0");
        const description = row.items ?? row.Description;
        const oldRate = text(row.old_rate ?? row["Old GST Rate"]);
        const newRate = text(row.new_rate ?? row["New GST Rate"]);
        // Do not infer tax values from prose when the source has no rate_list.
        const rates = row.rate_list ?? [];
        if (
          !/^\d{1,8}$/.test(rawCode) ||
          ![description, oldRate, newRate].every(
            (v) => typeof v === "string" && v.trim(),
          ) ||
          !Array.isArray(rates) ||
          !rates.every(
            (v) =>
              typeof v === "number" &&
              Number.isFinite(v) &&
              v >= 0 &&
              v <= 100 &&
              Math.abs(v * 100 - Math.round(v * 100)) < 1e-8,
          )
        ) {
          throw new Error(`${file}, row ${index + 1}: invalid HSN entry`);
        }
        const basisPoints = [
          ...new Set(rates.map((rate) => Math.round(rate * 100))),
        ].sort((a, b) => a - b);
        insert.run(
          code,
          description.trim(),
          oldRate.trim(),
          newRate.trim(),
          JSON.stringify(basisPoints),
          file,
        );
        count++;
      }
    }
    if (!count) throw new Error("No HSN rows imported");
    db.exec("COMMIT");
    if (db.prepare("PRAGMA quick_check").get().quick_check !== "ok")
      throw new Error("Reference database integrity check failed");
  } finally {
    db.close();
  }
  renameSync(draft, output);
  log(`Imported ${count} HSN entries from ${files.length} files.`);
} finally {
  rmSync(temporary, { recursive: true, force: true });
}
