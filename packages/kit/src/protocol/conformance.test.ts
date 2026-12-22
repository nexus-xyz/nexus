// Plays every scenario in crates/nexus-protocol/conformance against the in-memory fake server. The Rust fake
// (crates/nexus-protocol-fake) plays the same files.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, it } from "vitest";
import { type JsonObject, run, type Scenario } from "./conformance";
import { type Connection, FakeServer } from "./fake-server";

const DIR = fileURLToPath(new URL("../../../../crates/nexus-protocol/conformance/", import.meta.url));

function files(dir: string): string[] {
  return readdirSync(dir)
    .sort()
    .flatMap((name) => {
      const path = join(dir, name);
      if (statSync(path).isDirectory()) return files(path);
      return name.endsWith(".json") ? [path] : [];
    });
}

const scenarios = files(DIR).map((path) => JSON.parse(readFileSync(path, "utf8")) as Scenario);

it("finds the scenarios", () => {
  expect(scenarios.length).toBeGreaterThanOrEqual(15);
});

for (const scenario of scenarios) {
  it(scenario.name, () => run(scenario, new FakeServer()));
}

it("serves several apps at once", () => {
  const server = new FakeServer();
  const row = { id: "cs_a", title: "Plans", updatedAt: "2026-12-21T06:59:00Z" };
  server.setup({ sessions: [{ row }] });
  const turns: string[] = [];
  server.onTurn = (session, turn) => turns.push(`${session} ${turn}`);
  const [one, two] = [server.open(), server.open()];
  const say = (app: Connection, frame: JsonObject) => server.as(app, () => server.send(frame));
  const heard = (app: Connection) => {
    const frames: JsonObject[] = [];
    for (;;) {
      const next = server.as(app, () => server.receive());
      if (!("frame" in next)) return frames;
      frames.push(next.frame);
    }
  };
  for (const app of [one, two]) {
    say(app, { hello: { protocol: 2 } });
    say(app, { id: 1, call: "watchSession", args: { session: "cs_a", after: 0 } });
    heard(app);
  }
  say(one, { id: 2, call: "sendSessionMessage", args: { session: "cs_a", text: "Hello", idempotencyKey: "k-1" } });
  // The answer goes to the app that asked. The message goes to both.
  expect(heard(one).map((frame) => frame.event ?? "answer")).toEqual(["answer", "sessionEvents", "sessionEvents"]);
  expect(heard(two).map((frame) => frame.event ?? "answer")).toEqual(["sessionEvents", "sessionEvents"]);
  expect(turns).toEqual([`cs_a ${server.running("cs_a")}`]);
  server.close(two);
  server.emitDelta({ session: "cs_a", delta: { id: "m_1", text: "Hi" } });
  expect(heard(one)).toHaveLength(1);
  expect(heard(two)).toHaveLength(0);
});
