// The settings of the engine in the fake server, with the `engineSettings` operations, as the Rust fake's
// (crates/nexus-protocol-fake/src/engine_settings.rs).
import type { JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";
import type {
  CleanupChange,
  EngineSettings,
  Hook,
  HookChange,
  SubsessionsChange,
  UpdateEngineSettingsArgs,
  WorktreeFolder,
  WorktreesChange,
} from "./types";

const EVENTS = ["turnFinished", "needsYou", "settled", "snoozed", "archived", "checkFailed"];

const refused = (message: string, param: string) => new Refusal("invalid_request", message, param);

const usual = (name: string): WorktreeFolder => ({ path: `/home/person/${name}`, chosen: false });

/** The settings of a person who changed none. */
const defaults = (): EngineSettings => ({
  subsessions: {
    on: true,
    firstStart: "ask",
    runsOn: "agent",
    otherAgents: true,
    otherProjects: true,
    agents: { claude: true, codex: true, nexus: true },
  },
  worktrees: {
    folder: usual("nexus-worktrees"),
    reviews: usual("nexus-reviews"),
    branchPrefix: "nexus/",
    cleanup: { merged: false, archived: false },
  },
  hooks: { hooks: [], locked: false },
  localHistory: false,
  outsideAccess: false,
});

/** `most` or less. 0 takes the limit away. */
function limit(value: number, most: number, param: string): number | undefined {
  if (value > most) throw refused(`Pick at most ${most}.`, param);
  return value > 0 ? value : undefined;
}

/** The fields of `change` that have a value. */
type Given<T> = { [K in keyof T]?: NonNullable<T[K]> };

function given<T extends object>(change: T): Given<T> {
  return Object.fromEntries(Object.entries(change).filter(([, value]) => value != null)) as Given<T>;
}

function subsessions(now: EngineSettings["subsessions"], change: SubsessionsChange): EngineSettings["subsessions"] {
  const { agents = {}, commandWakes, ...rest } = given(change);
  if (rest.firstStart && !["ask", "new", "here"].includes(rest.firstStart)) {
    throw refused("Pick ask, new or here.", "subsessions.firstStart");
  }
  if (rest.runsOn && !["computer", "cloud", "agent"].includes(rest.runsOn)) {
    throw refused("Pick computer, cloud or agent.", "subsessions.runsOn");
  }
  const unknown = Object.keys(agents).find((agent) => !(agent in now.agents));
  if (unknown) throw refused(`There is no agent ${unknown}.`, "subsessions.agents");
  const next = { ...now, ...rest, agents: { ...now.agents, ...agents } };
  if (commandWakes !== undefined) next.commandWakes = limit(commandWakes, 1000, "subsessions.commandWakes");
  return next;
}

function folder(path: string, name: string, param: string): WorktreeFolder {
  const chosen = path.trim();
  if (!chosen) return usual(name);
  if (!chosen.startsWith("/") && chosen !== "$var:folder") throw refused(`${chosen} is not a full path.`, param);
  return { path: chosen, chosen: true };
}

function cleaned(now: EngineSettings["worktrees"]["cleanup"], change: CleanupChange): EngineSettings["worktrees"]["cleanup"] {
  const { idleDays, ...rest } = given(change);
  const next = { ...now, ...rest };
  if (idleDays !== undefined) next.idleDays = limit(idleDays, 365, "worktrees.cleanup.idleDays");
  return next;
}

function worktrees(now: EngineSettings["worktrees"], change: WorktreesChange): EngineSettings["worktrees"] {
  const next = { ...now };
  if (change.folder != null) next.folder = folder(change.folder, "nexus-worktrees", "worktrees.folder");
  if (change.reviews != null) next.reviews = folder(change.reviews, "nexus-reviews", "worktrees.reviews");
  if (change.branchPrefix != null) {
    next.branchPrefix = change.branchPrefix.trim();
    if (next.branchPrefix.includes(" ")) throw refused("A branch's name has no space.", "worktrees.branchPrefix");
  }
  if (change.cleanup) next.cleanup = cleaned(now.cleanup, change.cleanup);
  return next;
}

function hooks(now: Hook[], change: HookChange): Hook[] {
  const at = change.kind === "add" ? now.length : now.findIndex((hook) => hook.id === change.hook);
  if (at < 0) throw refused("There is no such hook.", "hooks.hook");
  if (change.kind === "remove") return now.filter((_, place) => place !== at);
  const command = change.command.trim();
  const timeoutSecs = change.timeoutSecs ?? 60;
  if (!EVENTS.includes(change.event)) throw refused("There is no such event.", "hooks.event");
  if (!command) throw refused("A hook needs a command.", "hooks.command");
  if (timeoutSecs < 1 || timeoutSecs > 600) throw refused("Pick from 1 to 600 seconds.", "hooks.timeoutSecs");
  const hook: Hook = { id: `${change.event}: ${command}`, event: change.event, command, timeoutSecs };
  if (now.some((other, place) => other.id === hook.id && place !== at)) {
    throw refused("This event already runs this command.", "hooks.command");
  }
  return [...now.slice(0, at), hook, ...now.slice(at + 1)];
}

export class FakeEngineSettings {
  private kept = defaults();

  now(): JsonObject {
    return JSON.parse(JSON.stringify(this.kept)) as JsonObject;
  }

  update(args: JsonObject): JsonObject {
    const change = args as unknown as UpdateEngineSettingsArgs;
    const now = this.kept;
    this.kept = {
      subsessions: change.subsessions ? subsessions(now.subsessions, change.subsessions) : now.subsessions,
      worktrees: change.worktrees ? worktrees(now.worktrees, change.worktrees) : now.worktrees,
      hooks: { ...now.hooks, hooks: change.hooks ? hooks(now.hooks.hooks, change.hooks) : now.hooks.hooks },
      localHistory: change.localHistory ?? now.localHistory,
      outsideAccess: change.outsideAccess ?? now.outsideAccess,
    };
    return this.now();
  }
}
