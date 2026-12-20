import {
  conflictChoices,
  createProjectMemoryClient,
  emptyMemoryState,
  enqueueCreate,
  enqueueDelete,
  enqueueEdit,
  resolveConflict,
  visibleNotes,
  type MemoryConflict,
  type MemoryConflictChoice,
  type MemorySeen,
  type ProjectMemoryState,
  type ProjectNoteDraft,
} from "@nexus/kit";
import { randomUUID } from "expo-crypto";
import { addNetworkStateListener } from "expo-network";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Alert, AppState } from "react-native";
import { useAuth } from "@/auth";
import { keepChange, memoryTicket, startSync, type MemoryTicket } from "@/project-memory-scope";
import { loadMemory, memoryKey } from "@/project-memory-store";
import { writable, type MemoryStatus, type SavedChange } from "@/project-memory-view";

/** What a save came to (`savedChange`), or `failed` when the phone could not store it. */
export type SaveOutcome = SavedChange | "failed";

/**
 * One project's memory on this phone: the copy, as rows, and the person's changes on it. It syncs when the view opens,
 * when the app comes back to the foreground and when the network returns. A change shows at once, as pending, and the
 * sync sends it. Everything it shows and keeps belongs to the signed-in account and this project: after a sign-out or
 * an account switch, it shows the new scope's copy, and late work of the old one is dropped. Nothing here logs a
 * note's text.
 */
export function useProjectMemory(projectId: string) {
  const { core, memoryAccount } = useAuth();
  const key = memoryAccount ? memoryKey(memoryAccount, projectId) : undefined;
  const [held, setHeld] = useState<{ key?: string; state: ProjectMemoryState; status: MemoryStatus }>(() => ({ key, state: key ? loadMemory(key) : emptyMemoryState(), status: "syncing" }));
  const current = held.key === key ? held : { key, state: key ? loadMemory(key) : emptyMemoryState(), status: "syncing" as MemoryStatus };
  const client = useMemo(() => (core ? createProjectMemoryClient(core.exchange) : undefined), [core]);
  const scope = useRef(key);
  scope.current = key;

  // Shows a copy only while it is still the view's scope.
  const show = useCallback((of: string, update: (now: typeof current) => Partial<typeof current>) => {
    if (scope.current !== of) return;
    setHeld((now) => {
      const base = now.key === of ? now : { key: of, state: loadMemory(of), status: "syncing" as MemoryStatus };
      return { ...base, ...update(base), key: of };
    });
  }, []);

  useEffect(() => {
    if (key) setHeld({ key, state: loadMemory(key), status: "syncing" });
  }, [key]);

  const sync = useCallback(() => {
    if (!key || !client) return;
    startSync(key, projectId, client, (state) => show(key, () => ({ state }))).then(
      (result) => result !== "ended" && show(key, () => ({ status: result })),
      () => show(key, () => ({ status: "retry" })),
    );
  }, [key, client, projectId, show]);

  useEffect(() => {
    sync();
    const foreground = AppState.addEventListener("change", (next) => next === "active" && sync());
    const network = addNetworkStateListener((now) => now.isConnected !== false && sync());
    return () => {
      foreground.remove();
      network.remove();
    };
  }, [sync]);

  const status = useRef(current.status);
  status.current = current.status;

  /**
   * A change of the person's, made in the sheet that took `ticket`: stored before it shows, then sent. It keeps nothing
   * once that scope ended, and queues a write only while memory takes writes now (`keepChange`).
   */
  const change = useCallback(
    (ticket: MemoryTicket | undefined, apply: (stored: ProjectMemoryState) => ProjectMemoryState): SaveOutcome => {
      try {
        const outcome = keepChange(ticket, key, status.current, apply);
        if (outcome === "refused" || !key) return outcome;
        show(key, () => ({ state: loadMemory(key) }));
        sync();
        return outcome;
      } catch {
        Alert.alert("The change was not kept", "This phone could not store it. Try again.");
        return "failed";
      }
    },
    [key, show, sync],
  );

  const ids = (noteId?: string) => ({ opId: randomUUID(), noteId: noteId ?? randomUUID() });
  const { state } = current;
  return {
    /** The copy this view shows now; a sheet's ticket must name it. */
    scope: key,
    state,
    status: current.status,
    rows: useMemo(() => visibleNotes(state), [state]),
    canWrite: writable(state, current.status),
    refresh: sync,
    /** Taken when a sheet opens: its saves keep nothing once this scope ends. */
    ticket: (): MemoryTicket | undefined => (key ? memoryTicket(key) : undefined),
    create: (ticket: MemoryTicket | undefined, draft: ProjectNoteDraft) => change(ticket, (s) => enqueueCreate(s, ids(), draft, Date.now())),
    edit: (ticket: MemoryTicket | undefined, noteId: string, draft: ProjectNoteDraft, seen: MemorySeen) => change(ticket, (s) => enqueueEdit(s, ids(noteId), draft, seen, Date.now())),
    remove: (ticket: MemoryTicket | undefined, noteId: string, seen: MemorySeen) => change(ticket, (s) => enqueueDelete(s, ids(noteId), seen, Date.now())),
    choices: (conflict: MemoryConflict) => conflictChoices(state, conflict),
    resolve: (ticket: MemoryTicket | undefined, conflict: MemoryConflict, choice: MemoryConflictChoice, seen: MemorySeen) =>
      change(ticket, (s) => resolveConflict(s, conflict.id, choice, ids(choice === "save-new" ? undefined : conflict.noteId), seen, Date.now())),
  };
}
