// Keeps types.ts equal to what generate.ts makes from crates/nexus-protocol/protocol.json.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, it } from "vitest";
import { generate } from "./generate";

const SOURCE = fileURLToPath(new URL("../../../../crates/nexus-protocol/protocol.json", import.meta.url));
const TYPES = fileURLToPath(new URL("./types.ts", import.meta.url));

it("types.ts is current with protocol.json", () => {
  const want = generate(JSON.parse(readFileSync(SOURCE, "utf8")));
  if (process.env.NEXUS_WRITE_PROTOCOL === "1") writeFileSync(TYPES, want);
  expect(readFileSync(TYPES, "utf8"), "types.ts is stale. Run `NEXUS_WRITE_PROTOCOL=1 npx vitest run packages/kit/src/protocol` and commit it.").toBe(want);
});
