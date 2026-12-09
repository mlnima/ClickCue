import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";

const inspect = async (directory) => {
  for (const file of await readdir(directory, { withFileTypes: true })) {
    if ([".git", "node_modules", "gen", "target", "test-results", ".cache"].includes(file.name)) {
      continue;
    }
    const path = join(directory, file.name);
    if (file.isDirectory()) await inspect(path);
    else if (/\.(rs|js|css|html|sh|bat|ps1|swift)$/.test(path)) {
      const lines = (await readFile(path, "utf8")).replace(/\r?\n$/, "").split(/\r?\n/);
      const issues = lines.flatMap((line, i) => ([...line].length > 100 ? [i + 1] : []));
      if (lines.length > 300 || issues.length) {
        console.error(path, lines.length, "lines; over width at", issues.join(", "));
        process.exitCode = 1;
      }
    }
  }
};
await inspect(".");
if (!process.exitCode) console.log("All source files meet the 300-line and 100-column limits.");
