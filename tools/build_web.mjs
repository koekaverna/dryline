// Builds the browser version into dist, or into the folder given.
// Usage: node tools/build_web.mjs [folder] [cargo target folder]
//
// Panic messages name source files by their full path. The home folder is cut out of
// them, so that a published build does not tell who made it.
import { spawnSync } from "node:child_process";
import { homedir } from "node:os";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const dist = resolve(process.argv[2] ?? resolve(root, "dist"));
const target = process.argv[3];

const { status, error } = spawnSync("trunk", ["build", "--release", "--dist", dist], {
  cwd: resolve(root, "crates/game"),
  stdio: "inherit",
  env: {
    ...process.env,
    CARGO_ENCODED_RUSTFLAGS: `--remap-path-prefix=${homedir()}=~`,
    ...(target && { CARGO_TARGET_DIR: resolve(target) }),
  },
});
if (error) console.error(`trunk did not start: ${error.message}`);
process.exit(status ?? 1);
