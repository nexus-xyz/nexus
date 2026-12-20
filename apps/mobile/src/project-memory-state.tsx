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
import { loadMemory, memoryKey, saveMemory } from "@/project-memory-store";
import { runSerial, syncProject, type SyncResult } from "@/project-memory-sync-task";

const epochs = new Map<string, number>();

/**
 * One project's memory on this phone: the copy, as rows, and the person's changes on it. It syncs when the view opens,
 * when the app comes back to the foreground and when the network returns. A change shows at once, as pending, and the
 * sync sends it. Nothing here logs a note's text.
 */
export function useProjectMemory(projectId: string) {
  const { core, memoryAccount } = useAuth();
  const key = memoryAccount ? memoryKey(memoryAccount, projectId) : undefined;
  const [state, setState] = useState<ProjectMemoryState>(() => (key ? loadMemory(key) : emptyMemoryState()));
  const [status, setStatus] = useState<SyncResult | "syncing">("syncing");
  const client = useMemo(() => (core ? createProjectMemoryClient(core.exchange) : undefined), [core]);
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    if (key) setState(loadMemory(key));
    return () => {
      alive.current = false;
    };
  }, [key]);

  const sync = useCallback(() => {
    if (!key || !client) return;
    void runSerial(key, () =>
      syncProject({
        api: client,
        projectId,
        load: () => loadMemory(key),
        save: (next) => {
          saveMemory(key, next);
          if (alive.current) setState(next);
        },
        epoch: () => epochs.get(key) ?? 0,
        bumpEpoch: () => epochs.set(key, (epochs.get(key) ?? 0) + 1),
        now: Date.now,
      }),
    ).then(
      (result) => alive.current && setStatus(result),
      () => alive.current && setStatus("retry"),
    );
  }, [key, client, projectId]);

  useEffect(() => {
    sync();
    const foreground = AppState.addEventListener("change", (next) => next === "active" && sync());
    const network = addNetworkStateListener((now) => now.isConnected !== false && sync());
    return () => {
      foreground.remove();
      network.remove();
    };
  }, [sync]);

  /** A change of the person's, stored before it shows, then sent. False when storage refused it. */
  const change = useCallback(
    (apply: (current: ProjectMemoryState) => ProjectMemoryState): boolean => {
      if (!key) return false;
      try {
        const next = apply(loadMemory(key));
        saveMemory(key, next);
        setState(next);
      } catch {
        Alert.alert("The change was not kept", "This phone could not store it. Try again.");
        return false;
      }
      sync();
      return true;
    },
    [key, sync],
  );

  const ids = (noteId?: string) => ({ opId: randomUUID(), noteId: noteId ?? randomUUID() });
  return {
    state,
    status,
    rows: useMemo(() => visibleNotes(state), [state]),
    canWrite: state.canWrite && !state.held,
    refresh: sync,
    create: (draft: ProjectNoteDraft) => change((s) => enqueueCreate(s, ids(), draft, Date.now())),
    edit: (noteId: string, draft: ProjectNoteDraft, seen: MemorySeen) => change((s) => enqueueEdit(s, ids(noteId), draft, seen, Date.now())),
    remove: (noteId: string, seen: MemorySeen) => change((s) => enqueueDelete(s, ids(noteId), seen, Date.now())),
    choices: (conflict: MemoryConflict) => conflictChoices(state, conflict),
    resolve: (conflict: MemoryConflict, choice: MemoryConflictChoice, seen: MemorySeen) =>
      change((s) => resolveConflict(s, conflict.id, choice, ids(choice === "save-new" ? undefined : conflict.noteId), seen, Date.now())),
  };
}
