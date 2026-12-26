// The `ownSessionWorktrees` operation of the fake server, as the Rust fake's (crates/nexus-protocol-fake/src/own_worktrees.rs).
// No other app runs on its computer, and each session it has owns its folder.
import type { Json, JsonObject } from "./conformance";
import { FOLDER } from "./fake-projects";
import { Refusal } from "./fake-refusal";

export function ownWorktrees(args: JsonObject, known: (session: string) => boolean): JsonObject {
  if (args.otherData !== FOLDER) {
    throw new Refusal("invalid_request", "There is no such folder on this computer.", "otherData");
  }
  const ids = (args.sessions as Json[]).map((named) => String((named as JsonObject).session));
  return {
    owned: ids.filter(known),
    left: ids
      .filter((id) => !known(id))
      .map((session) => ({ session, what: "folder", reason: `No session ${session}.` })),
  };
}
