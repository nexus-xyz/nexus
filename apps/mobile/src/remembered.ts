import type { AgentMemoryChange, AgentRemembered } from "@nexus/kit";

/**
 * "Remembered" with Undo (P-156): each note a reply says Nexus kept (`rememberedNotes`) is a row under the reply.
 * Undo forgets that note at once (`DELETE /agent/memory/notes/{id}`), and the row then says so.
 */
export type RememberedState = "kept" | "forgetting" | "forgotten" | "failed";

/** The row's words, and its action when it has one. */
export function rememberedRow(note: AgentRemembered, state: RememberedState): { text: string; action?: string } {
  switch (state) {
    case "kept":
      return { text: `Remembered: ${note.text}`, action: "Undo" };
    case "forgetting":
      return { text: `Remembered: ${note.text}` };
    case "forgotten":
      return { text: "Forgotten." };
    case "failed":
      return { text: `Remembered: ${note.text}. Undo did not go through.`, action: "Try again" };
  }
}

/** The state after Undo's call. A note that was already gone counts as forgotten. */
export function afterUndo(change: AgentMemoryChange | undefined): RememberedState {
  return change && change.kind !== "failed" ? "forgotten" : "failed";
}
