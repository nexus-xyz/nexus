// The conformance scenarios in crates/nexus-protocol/conformance, for the tests. It reads files, so an app cannot use it.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import type { Scenario } from "./conformance";

const DIR = fileURLToPath(new URL("../../../../crates/nexus-protocol/conformance/", import.meta.url));

export const scenarios: Scenario[] = readdirSync(DIR, { recursive: true, encoding: "utf8" })
  .filter((name) => name.endsWith(".json"))
  .sort()
  .map((name) => JSON.parse(readFileSync(join(DIR, name), "utf8")) as Scenario);
