import type { CloudMachine, Session } from "@nexus/kit";
import { RelayError, type RelayFile } from "@nexus/kit/cloud-relay";
import { cloudError } from "./cloud-sessions";
import type { StartRecord, StartRecords } from "./cloud-start-record";
import { WAKE_EVERY_MS, WAKE_LOOKS, type CloudSteer, type SteerTarget } from "./cloud-steer";

const WAIT_MS = WAKE_EVERY_MS * WAKE_LOOKS;
const TIMEOUT = "The machine took too long to start.";
const FOLLOW_UP = "Files for this task";

type StartSession = Pick<Session, "threadId" | "state"> & { machine: Pick<CloudMachine, "id" | "hostOnline" | "state"> | null };
type Core = { cloudSession: (id: string, signal: AbortSignal) => Promise<StartSession> };
type Send = CloudSteer["sendFiles"];
type Status = { kind: "waiting" | "sending" | "sent" } | { kind: "failed"; message: string };

async function waitForHost(core: Core, id: string, retrying: boolean): Promise<SteerTarget> {
  const controller = new AbortController();
  const { signal } = controller;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const deadline = new Promise<never>((_, reject) => {
    timer = setTimeout(() => {
      controller.abort();
      reject(new Error(TIMEOUT));
    }, WAIT_MS);
  });
  const poll = async () => {
    while (!signal.aborted) {
      const { machine, threadId, state } = await core.cloudSession(id, signal);
      if (signal.aborted) break;
      if (state === "failed" || state === "stopped" || machine?.state === "failed" || machine?.state === "gone") {
        throw new Error("The session's machine is unavailable.");
      }
      // A retry also lets CloudSteer wake a machine that went to sleep after starting.
      const canWake = retrying && (machine?.state === "sleeping" || machine?.state === "stopping");
      if (threadId && machine && (machine.hostOnline || canWake)) return { sessionId: id, threadId, machineId: machine.id };
      await new Promise((resolve) => setTimeout(resolve, WAKE_EVERY_MS));
    }
    throw new Error(TIMEOUT);
  };
  try {
    return await Promise.race([poll(), deadline]);
  } finally {
    clearTimeout(timer);
  }
}

/** The sessions whose files are on their way now, under any sign-in: nothing is lost yet. */
const delivering = new Set<string>();

class CloudStartFiles {
  private status: Status = { kind: "waiting" };
  private readonly listeners = new Set<() => void>();

  constructor(
    private readonly core: Core,
    private readonly id: string,
    private files: readonly RelayFile[],
    private readonly send: Send,
    private readonly records: StartRecords,
    private readonly done: () => void,
  ) {}

  snapshot = () => this.status;
  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  private show(status: Status) {
    this.status = status;
    for (const listener of this.listeners) listener();
  }

  retry = () => { if (this.status.kind === "failed") void this.deliver(true); };

  /** Only a record that is still there: sign-out, Delete or the person may have removed it. */
  private record(state: StartRecord["state"]) {
    const held = this.records.load(this.id);
    if (held) this.records.save(this.id, { ...held, state });
  }

  async deliver(retrying: boolean) {
    delivering.add(this.id);
    // Files that may have arrived once stay so, also when a later try fails.
    const unsure = this.records.load(this.id)?.state === "unknown";
    this.show({ kind: "waiting" });
    try {
      const target = await waitForHost(this.core, this.id, retrying);
      this.record("unknown");
      this.show({ kind: "sending" });
      await this.send(target, FOLLOW_UP, this.files, false);
      this.files = [];
      delivering.delete(this.id);
      this.done();
      this.records.remove(this.id);
      this.show({ kind: "sent" });
    } catch (error) {
      const reason = cloudError(error, "session");
      const unconfirmed = error instanceof RelayError && error.kind === "unconfirmed";
      const message = unconfirmed ? reason : `Could not send your files. ${reason}`;
      delivering.delete(this.id);
      this.record(unsure || unconfirmed ? "unknown" : "failed");
      this.show({ kind: "failed", message });
    }
  }
}

// Keep the files with their session and sign-in even if the screen closes while the machine starts.
const pending = new WeakMap<Core, Map<string, CloudStartFiles>>();

export function keepCloudStartFiles(core: Core, id: string, files: readonly RelayFile[], send: Send, records: StartRecords): void {
  if (!files.length) return;
  const sessions = pending.get(core) ?? new Map<string, CloudStartFiles>();
  if (sessions.has(id)) return;
  const start = new CloudStartFiles(core, id, files, send, records, () => sessions.delete(id));
  sessions.set(id, start);
  pending.set(core, sessions);
  records.save(id, { names: files.map(({ name }) => name), state: "waiting" });
  void start.deliver(false);
}

export function cloudStartFiles(core: Core, id: string) {
  return pending.get(core)?.get(id);
}

/** Session `id`'s record holds files that nothing sends any more: the app closed, or the sign-in changed. */
export const startFilesLost = (core: Core, id: string) => !delivering.has(id) && !cloudStartFiles(core, id);
