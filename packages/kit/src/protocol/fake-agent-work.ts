// The `agentWork` operations of the fake server, as the Rust fake's (crates/nexus-protocol-fake/src/agent_work.rs).
// The fake's agent has no tasks, and no setup script.
import type { JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";
import type { FakeWorkspace } from "./fake-workspace";

interface Works {
  row: JsonObject;
  running?: string | null;
  events: JsonObject[];
  workspace: FakeWorkspace;
}

const refused = (message: string, param?: string) => new Refusal("invalid_request", message, param);

function runs({ row }: Works): void {
  if (row.state === "stopped") throw refused("The agent is not running.");
}

function rests({ running }: Works): void {
  if (running) throw refused("Wait for the turn to end.");
}

export function readAgentWork(name: string, session: Works): JsonObject {
  runs(session);
  if (name === "readTaskOutput") throw refused("The agent has no such command.");
  return { connection: { generation: "1", reportedAt: 0, model: session.row.model ?? null, attribution: {} } };
}

/** `store` adds an event to the session's log, once the call has its answer. */
export function changeAgentWork(name: string, session: Works, args: JsonObject, store: (event: JsonObject) => void): JsonObject {
  switch (name) {
    case "changeTask": {
      const { kind } = args.change as JsonObject;
      if (kind === "stop") return {};
      if (kind !== "background") throw refused(`There is no change ${String(kind)}.`);
      runs(session);
      return { backgrounded: false };
    }
    case "compactSession":
      runs(session);
      rests(session);
      return {};
    case "restoreSessionFiles":
      if (!session.events.some(({ seq, event }) => seq === args.after && (event as JsonObject).kind === "turnEnd")) {
        throw refused("That turn is not a finished turn of this session.", "after");
      }
      if (args.dryRun !== true) {
        rests(session);
        // No turn of the fake changes a file, so none comes back.
        store({ kind: "revert", turn: args.after ?? null, files: 0 });
      }
      return { files: 0 };
    case "changeSessionWorktree": {
      const { workspace, row } = session;
      const own = workspace.ownBranch !== undefined;
      if (args.change === "move" && !own) {
        workspace.moveToOwnBranch(`nexus/${String(row.id)}`);
        return { row };
      }
      const reasons: Record<string, string> = {
        move: "This session already works in a worktree of its own.",
        remove: own ? "The fake keeps a session's worktree." : "This session has no worktree to remove.",
      };
      throw refused(reasons[String(args.change)] ?? `This server does not know ${String(args.change)}.`, "change");
    }
    default:
      return {};
  }
}
