// What an update of the fake engine waits for, as crates/nexus-protocol-fake/src/engine_update.rs has it: its turns and
// questions, the commands in its terminals, and the install of an agent.
import type { JsonObject } from "./conformance";

interface Working {
  running?: unknown;
  prompts: ReadonlyMap<string, unknown>;
  terminals: { view(): JsonObject }[];
}

function kindOf({ kind, state, command }: JsonObject): string | undefined {
  if (kind === "command" && state === "awaitingUser") return "question";
  if (kind === "command" && (state === "starting" || state === "running")) return "command";
  // Its shells have no processes: one runs something when it was opened with a command.
  return kind === "shell" && state === "running" && typeof command === "string" ? "terminal" : undefined;
}

export function updateWaitsFor(sessions: ReadonlyMap<string, Working>, agents: JsonObject[]): JsonObject {
  const waitsFor: JsonObject[] = [];
  for (const [session, { running, prompts, terminals }] of [...sessions].sort(([a], [b]) => (a < b ? -1 : 1))) {
    if (prompts.size > 0) waitsFor.push({ kind: "question", session });
    else if (running !== undefined) waitsFor.push({ kind: "turn", session });
    for (const terminal of terminals.map((other) => other.view())) {
      const kind = kindOf(terminal);
      if (kind) waitsFor.push({ kind, session, title: String(terminal.title), terminal: String(terminal.id) });
    }
  }
  for (const { name, install } of agents) {
    const run = (install as JsonObject).run as JsonObject | undefined;
    if (run?.state === "running") waitsFor.push({ kind: "agentInstall", title: String(name) });
  }
  return { waitsFor };
}
