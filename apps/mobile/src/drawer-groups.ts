/**
 * The drawer's sessions as the desktop's sidebar groups them (GPUI `sidebar_groups.rs`): Projects, then Recent. A cloud
 * session with a project sits under it; a chat, and a cloud session with no project, sit in Recent. A session is in one
 * place, never two. No React Native, so vitest runs it.
 */
import { cloudTrees, type CloudListRow } from "./cloud-sessions";
import { agentName } from "./code-sessions";
import type { UnifiedSession } from "./session-history";

/**
 * A session's state as its mark shows it (GPUI `sidebar.rs` `status_mark`). `working`: the agent runs. `needsYou`: it
 * waits on an approval or a question. `failed`: it ended in an error. `idle`: anything else, a chat always.
 */
export type RowState = "working" | "needsYou" | "failed" | "idle";

const active = (state: RowState) => state === "working" || state === "needsYou";

/** The first `rows` sessions at rest or failed, and every one that works or needs you. */
function capIdle<T>(items: readonly T[], state: (item: T) => RowState, rows: number): { kept: T[]; more: boolean } {
  let idle = 0;
  const kept = items.filter((item) => active(state(item)) || idle++ < rows);
  return { kept, more: idle > rows };
}

/** What a row says in place of its age while its session works or waits on you. None at rest or failed. */
export function stateWord(state: RowState): "Working" | "Needs you" | null {
  return state === "working" ? "Working" : state === "needsYou" ? "Needs you" : null;
}

/** The strongest state among sessions a folded project hides: Needs you outranks Working. None when neither shows. */
export function loudest(states: Iterable<RowState>): "working" | "needsYou" | null {
  let found: "working" | "needsYou" | null = null;
  for (const state of states) {
    if (state === "needsYou") return "needsYou";
    if (state === "working") found = "working";
  }
  return found;
}

/** How many sessions at rest Recent shows before See all. Working and needs-you sessions always show. */
export const RECENT_ROWS = 8;

/** How the drawer groups its sessions: by project, by where they run, by state, or in one list. */
export type DrawerGrouping = "folder" | "machine" | "status" | "none";

/** One row of the drawer and the full list: a chat, or a cloud session (`cloud-sessions.ts`), with the same marks. */
export type DrawerEntry =
  | { kind: "session"; key: string; updatedAt: string; state: RowState; session: UnifiedSession }
  | { kind: "cloud"; key: string; updatedAt: string; state: RowState; cloud: CloudListRow; children: CloudListRow[] };

export interface EntryGroup {
  key?: string;
  name: string;
  /** Needs you first, then newest first. */
  entries: DrawerEntry[];
}

const sessionEntry = (session: UnifiedSession): DrawerEntry =>
  ({ kind: "session", key: `${session.source}:${session.id}`, updatedAt: session.updatedAt, state: "idle", session });
/** A root cloud session with its subsessions under it. It sorts as its loudest session, so a child that needs you shows. */
const cloudEntry = ({ row, children }: { row: CloudListRow; children: CloudListRow[] }): DrawerEntry => {
  const newest = [row, ...children].reduce((a, b) => Date.parse(b.updatedAt) > Date.parse(a.updatedAt) ? b : a).updatedAt;
  const state = children.some((child) => child.state === "needsYou") ? "needsYou" : row.state;
  return { kind: "cloud", key: row.key, updatedAt: newest, state, cloud: row, children };
};

/**
 * Sessions that need you come first, so a project's first rows always show them; the rest keep their
 * order, newest first.
 */
export function needsYouFirst(entries: readonly DrawerEntry[]): DrawerEntry[] {
  const newest = [...entries].sort((a, b) => Date.parse(b.updatedAt) - Date.parse(a.updatedAt));
  return [...newest.filter((entry) => entry.state === "needsYou"), ...newest.filter((entry) => entry.state !== "needsYou")];
}

/**
 * The drawer's groups. By folder, a cloud session joins its project's group; the rest sit in Recent. By machine, chats
 * are one group and cloud sessions another. By status, each joins its state's group. Recent keeps every session that
 * works or needs you and the first `recentRows` of the rest, and `more` says whether it held more.
 */
export function drawerEntries(
  sessions: readonly UnifiedSession[],
  grouping: DrawerGrouping,
  cloud: readonly CloudListRow[] = [],
  recentRows = RECENT_ROWS,
): { projects: EntryGroup[]; recent: DrawerEntry[]; more: boolean } {
  const projects: EntryGroup[] = [];
  const recent: DrawerEntry[] = [];
  const groupNamed = (name: string, key?: string) => {
    const found = projects.find((group) => key ? group.key === key : !group.key && group.name.toLowerCase() === name.toLowerCase());
    if (found) return found;
    const made: EntryGroup = { ...(key ? { key } : {}), name, entries: [] };
    projects.push(made);
    return made;
  };
  for (const entry of sessions.map(sessionEntry)) {
    if (grouping === "machine") groupNamed("Chat", "chat").entries.push(entry);
    else if (grouping === "status") groupNamed("Idle and done").entries.push(entry);
    else recent.push(entry);
  }
  for (const tree of cloudTrees(cloud)) {
    const row = tree.row;
    const entry = cloudEntry(tree);
    if (grouping === "folder" && row.project) groupNamed(row.project).entries.push(entry);
    else if (grouping === "machine") groupNamed("Cloud", "cloud").entries.push(entry);
    else if (grouping === "status") groupNamed(entry.state === "needsYou" ? "Waiting on you" : entry.state === "working" ? "Working" : "Idle and done").entries.push(entry);
    else recent.push(entry);
  }
  const ordered = needsYouFirst(recent);
  const { kept, more } = grouping === "folder" ? capIdle(ordered, (entry) => entry.state, recentRows) : { kept: ordered, more: false };
  return {
    projects: projects.map((group) => ({ ...group, entries: needsYouFirst(group.entries) })),
    recent: kept,
    more,
  };
}

/** The full Sessions list's sections: pending decisions first, then what runs, then the rest by day. */
export function entrySections(entries: readonly DrawerEntry[], now = new Date()) {
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1).getTime();
  const groups: Record<"Needs you" | "Running" | "Done today" | "Yesterday" | "Earlier", DrawerEntry[]> = {
    "Needs you": [], Running: [], "Done today": [], Yesterday: [], Earlier: [],
  };
  for (const entry of [...entries].sort((a, b) => Date.parse(b.updatedAt) - Date.parse(a.updatedAt))) {
    const at = Date.parse(entry.updatedAt);
    const title = entry.state === "needsYou" ? "Needs you" : entry.state === "working" ? "Running"
      : at >= today ? "Done today" : at >= yesterday ? "Yesterday" : "Earlier";
    groups[title].push(entry);
  }
  return Object.entries(groups).flatMap(([title, data]) => data.length ? [{ key: title, title, data }] : []);
}

/** Every session as an entry: chats, then cloud sessions. */
export const allEntries = (sessions: readonly UnifiedSession[], cloud: readonly CloudListRow[] = []): DrawerEntry[] =>
  [...sessions.map(sessionEntry), ...cloudTrees(cloud).map(cloudEntry)];

const filterName = (name: string) => name.trim().toLowerCase().replace(/[ -]+/g, "-");
/** A chat runs on Nexus's own agent. */
const CHAT_AGENT = "nexus";

export function drawerAgents(sessions: readonly UnifiedSession[], cloud: readonly CloudListRow[] = []): { id: string; label: string }[] {
  const names = new Map<string, string>();
  for (const id of [...sessions.map(() => CHAT_AGENT), ...cloud.map((row) => row.agent)]) {
    if (id && !names.has(id)) names.set(id, agentName(id) ?? id);
  }
  return [...names].map(([id, label]) => ({ id, label })).sort((a, b) => a.label.localeCompare(b.label));
}

function agentFilter(query: string): ((id: string | null) => boolean) | undefined {
  const name = filterName(query.replace(/^agent:\s*/i, ""));
  if (!name) return;
  return (id) => id !== null && [id, agentName(id) ?? id].some((value) => filterName(value) === name);
}

export function filterDrawerSessions(sessions: readonly UnifiedSession[], query: string): readonly UnifiedSession[] {
  const matches = agentFilter(query);
  return !matches || matches(CHAT_AGENT) ? sessions : [];
}

export function filterCloudSessions(rows: readonly CloudListRow[], query: string): readonly CloudListRow[] {
  const matches = agentFilter(query);
  return matches ? rows.filter((row) => matches(row.agent)) : rows;
}
