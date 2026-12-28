// The independence test's second client, against the in-memory fake server.
import { expect, it } from "vitest";
import { Client, type Transport } from "./client";
import type { JsonObject } from "./conformance";
import { FakeServer } from "./fake-server";
import { type Said, takeOver } from "./second-client";

const SESSION = "cs_a";
const TURN_TEXT_UNITS = 10;

/** The fake server, on a connection that brings each frame at once. */
function serve(events: JsonObject[]): { server: FakeServer; transport: Transport; deliver(): void } {
  const server = new FakeServer();
  const row = { id: SESSION, kind: "code", state: "running", busy: true };
  server.setup({ token: "t", limits: { turnTextUnits: TURN_TEXT_UNITS }, sessions: [{ row, events }] });
  let deliver = () => {};
  const transport: Transport = {
    open(app) {
      server.connect();
      deliver = () => {
        for (let got = server.receive(); "frame" in got; got = server.receive()) app.text(JSON.stringify(got.frame));
      };
      queueMicrotask(() => app.open());
      return {
        send(text) {
          server.send(JSON.parse(text));
          queueMicrotask(deliver);
        },
        close() {},
      };
    },
  };
  return { server, transport, deliver: () => deliver() };
}

it("recovers the text, answers the prompt and reads the turn's whole result", async () => {
  const { server, transport, deliver } = serve([
    { kind: "user", text: "Fix it" },
    { kind: "turnStart", turnId: "tu_1" },
  ]);
  server.emitDelta({ session: SESSION, delta: { id: "m_1", text: "The first" } });

  // The test plays the agent: each step waits for what the client did.
  const answer = "The first client left. 😀 The second one did not.";
  const said: Said[] = [];
  const play = (one: Said) => {
    said.push(one);
    if (one.kind === "answered") {
      server.emit({ session: SESSION, event: { kind: "text", id: "m_1", text: answer } });
      server.emit({ session: SESSION, event: { kind: "turnEnd", turnId: "tu_1", status: "completed", costUsd: 0.25 } });
    } else if (one.partials.m_1 === "The first") {
      server.emitDelta({ session: SESSION, delta: { id: "m_1", offset: 9, text: " client left." } });
    } else if (one.partials.m_1) {
      server.emit({ session: SESSION, event: { kind: "approval", requestId: "rq_1", tool: "Bash", description: "Run it" } });
    }
    queueMicrotask(deliver);
  };
  const client = new Client({ client: { name: "second", version: "1" }, tokens: "t" }, transport);
  const outcome = await takeOver(client, SESSION, play);
  client.close();

  expect(said).toEqual([
    { kind: "text", partials: { m_1: "The first" } },
    { kind: "text", partials: { m_1: "The first client left." } },
    { kind: "answered", requestId: "rq_1", summary: "Run it" },
    { kind: "text", partials: {} },
  ]);
  expect(outcome).toMatchObject({ seqs: [1, 2, 3, 4, 5, 6], text: answer, prompts: 0 });
  expect(outcome.turn).toMatchObject({ id: "tu_1", state: "done", result: { text: answer, costUsd: 0.25 } });
});

it("says why it cannot follow the session", async () => {
  const { transport } = serve([]);
  const client = new Client({ client: { name: "second", version: "1" }, tokens: "t" }, transport);
  await expect(takeOver(client, "cs_other")).rejects.toThrow("session_not_found");
  client.close();
});
