import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { assertBunVersion, readBunPin } from "./bun-pin.mjs";

// Read from the checkout that contains this script, never an inherited cwd.
const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

try {
  const actual = Bun.version;
  assertBunVersion(actual, readBunPin(root));
  console.log(`bun --version ${actual} matches .bun-version and the site packageManager mirror`);
} catch (error) {
  console.error(error.message);
  process.exit(1);
}
