import { CoreError, type CloudMachine, type Session } from "@nexus/kit";
import { cloudSessionTitle } from "@nexus/kit/cloud-session-helpers";
import { LIMIT_REACHED, shownError } from "./shown-error";

export type CloudSessions = { state: "ready"; sessions: Session[] } | { state: "disabled" } | { state: "error"; error: string };

export function cloudError(error: unknown): string {
  if (error instanceof CoreError) {
    if (error.code === "github_connection_required" || error.code === "credentials_required" || error.code === "connection_required") return "Connect your GitHub account to show you can read this repository.";
    if (error.code === "connection_expired") return "Reconnect your GitHub account, then try again.";
    if (error.code === "account_required") return "Choose the GitHub account that can read this repository.";
    if (error.code === "repo_setup_unavailable") return "The Nexus GitHub App cannot access this repository.";
    if (error.code === "session_ended") return "This session ended. Start a new one to go on.";
    // Gateway's words for these name Billing as the way to run more, which the phone may not (App Review 3.1.1).
    if (error.code === "cloud_trial_limit") return "This organization ran all the cloud time it has for now.";
    if (error.code === "cloud_trial_busy") return "Another cloud machine is running. Put it to sleep or try again in a few minutes.";
    if (error.code === "budget_exceeded") return LIMIT_REACHED;
    if (error.status === 404) return "This Gateway does not have Cloud sessions enabled.";
  }
  // Any other words that send the person to pay become a fact (`shown-error.ts`).
  return error instanceof Error ? shownError(error, "Could not reach Cloud sessions.") : "Could not reach Cloud sessions.";
}

export function cloudStatus(session: Session): string {
  if (session.state === "stopped") return "Stopped";
  if (session.state === "failed" || session.machine?.state === "failed" || session.machine?.state === "gone") return "Failed";
  if (session.machine?.state === "sleeping" || session.machine?.state === "stopping") return "Sleeping";
  return session.state === "starting" ? "Starting" : "Running";
}

/**
 * A cloud session as the phone lists it, one row for each: a session Gateway started (`/v1/sessions`, `cs_…`), or a
 * desktop session's cloud machine (`/v1/cloud/machines`, one machine for each desktop session). Both are the
 * workbench thread `threadId` on the machine `machineId`, and that pair is what a push names.
 */
export interface CloudRow {
  /** `cloud:<machine>` (a machine has one session), or `cloud:<cs_…>` before its machine is known. */
  key: string;
  /** A session Gateway started: its `cs_…`. Null for a desktop session's machine. */
  sessionId: string | null;
  machineId: string | null;
  threadId: string | null;
  title: string;
  /** The project, as the desktop names it: the repository's name. Null when Gateway does not say. */
  project: string | null;
  updatedAt: string;
  /** Its agent may be working: a session that starts or runs, or a machine that is up. */
  live: boolean;
  /** It ended in a failure: the session, or its machine. */
  failed: boolean;
  /** The machine sleeps, or is gone: no host answers until it wakes. */
  asleep: boolean;
}

const MACHINE_DOWN: ReadonlySet<CloudMachine["state"]> = new Set(["sleeping", "stopping", "failed", "gone"]);

/** `owner/name` (or a URL) as the desktop's project name: `name`. */
export function projectOfRepo(repo: string | null | undefined): string | null {
  const name = repo?.trim().replace(/\.git$/i, "").replace(/\/+$/, "").split(/[/:]/).pop()?.trim();
  return name || null;
}

/**
 * Gateway's sessions and machines as one list, newest first. A session's machine is listed once, as the session. A
 * machine made before sessions (no `sessionId`) holds no session, so it is left out.
 */
export function cloudRows(sessions: readonly Session[], machines: readonly CloudMachine[]): CloudRow[] {
  const rows: CloudRow[] = [];
  const held = new Set<string>();
  for (const session of sessions) {
    const machine = session.machine;
    if (machine) held.add(machine.id);
    const down = !!machine && MACHINE_DOWN.has(machine.state);
    rows.push({
      key: `cloud:${machine?.id ?? session.id}`,
      sessionId: session.id,
      machineId: machine?.id ?? null,
      threadId: session.threadId,
      title: cloudSessionTitle(session),
      project: projectOfRepo(session.repo),
      updatedAt: session.updatedAt,
      live: (session.state === "running" || session.state === "starting") && !down,
      failed: session.state === "failed" || machine?.state === "failed" || machine?.state === "gone",
      asleep: down,
    });
  }
  for (const machine of machines) {
    if (held.has(machine.id) || !machine.sessionId) continue;
    rows.push({
      key: `cloud:${machine.id}`,
      sessionId: null,
      machineId: machine.id,
      threadId: machine.sessionId,
      title: machine.title?.trim() || machine.name || "Cloud session",
      project: null,
      updatedAt: machine.sleepingSince ?? machine.createdAt,
      live: !MACHINE_DOWN.has(machine.state),
      failed: machine.state === "failed",
      asleep: MACHINE_DOWN.has(machine.state),
    });
  }
  return rows.sort((a, b) => Date.parse(b.updatedAt) - Date.parse(a.updatedAt));
}

/** The latest event of a session's history, as far as its row cares. */
export type LatestEvent = { kind: string; status?: string; at?: number };

/** The latest event's kind and status from a stored body; undefined when it does not read. */
export function latestOf(body: string | null | undefined, at?: number): LatestEvent | undefined {
  if (!body) return undefined;
  try {
    const value = JSON.parse(body) as { kind?: unknown; status?: unknown };
    if (typeof value?.kind !== "string") return undefined;
    return { kind: value.kind, ...(typeof value.status === "string" ? { status: value.status } : {}), ...(at !== undefined ? { at } : {}) };
  } catch {
    return undefined;
  }
}

/**
 * A cloud row's mark, as a computer session's (`drawer-groups.ts` `RowState`): its latest event asks you something
 * (an approval or a question), its agent works, it failed, or it rests. The row reads only that one event, as the
 * computer sessions' list does.
 */
export function cloudRowState(row: Pick<CloudRow, "live" | "failed">, latest: LatestEvent | undefined): "working" | "needsYou" | "failed" | "idle" {
  if (row.failed) return "failed";
  if (!row.live) return "idle";
  if (latest?.kind === "approval") return "needsYou";
  if (latest?.kind === "turnEnd") return latest.status === "error" ? "failed" : "idle";
  return "working";
}

/** Whether the agent is in a turn: its last `turnStart` has no `turnEnd` after it. */
export function turnOpen(events: readonly { kind: string }[]): boolean {
  for (let i = events.length - 1; i >= 0; i--) {
    const kind = events[i]!.kind;
    if (kind === "turnEnd") return false;
    if (kind === "turnStart") return true;
  }
  return false;
}

/**
 * How the phone steers a cloud session. A message to a session Gateway started goes through Gateway's own route
 * (`POST /v1/sessions/{id}/messages`), which wakes its machine and keeps the message's order. Everything else goes to the
 * machine's host over its stream, as the desktop sends it: a desktop session's message, an approval's answer, and Stop.
 */
export function steerRoute(action: "send" | "approve" | "stop", row: Pick<CloudRow, "sessionId">): "gateway" | "host" {
  return action === "send" && row.sessionId ? "gateway" : "host";
}

/** A cloud row with its mark, read from its latest event. */
export type CloudListRow = CloudRow & { state: ReturnType<typeof cloudRowState> };

/** The route of a cloud session's screen: by its `cs_…`, or by its machine and thread. */
export function cloudHref(row: Pick<CloudRow, "sessionId" | "machineId" | "threadId">, ask = false) {
  const params: Record<string, string> = row.sessionId
    ? { id: row.sessionId }
    : { id: row.machineId ?? "", ...(row.threadId ? { thread: row.threadId } : {}) };
  if (ask) params.ask = "1";
  return { pathname: "/cloud-sessions/[id]" as const, params };
}
