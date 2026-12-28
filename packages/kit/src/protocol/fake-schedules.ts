// The scheduled sessions of the fake's computer, as the Rust fake's (crates/nexus-protocol-fake/src/schedules.rs). No
// run starts by itself: `runSchedule` starts one, and the setup gives the ones that ran, or that an agent added.
import type { Json, JsonObject, SetupSchedule } from "./conformance";
import { Refusal } from "./fake-refusal";
import { refused as startRefused } from "./fake-start";

const AGENTS = ["claude", "codex", "nexus"];
const MODES = ["default", "auto", "acceptEdits", "plan", "bypassPermissions"];
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
/** What a schedule is when the caller says nothing else. */
const DEFAULTS = {
  title: "",
  agent: "claude",
  mode: "default",
  provider: "nexus",
  worktree: true,
  enabled: true,
  runsPerDay: 12,
  catchUp: true,
  overlap: "skip",
};
const FIELDS = [
  "project",
  "title",
  "agent",
  "model",
  "effort",
  "mode",
  "provider",
  "worktree",
  "repo",
  "when",
  "enabled",
  "runsPerDay",
  "catchUp",
  "overlap",
  "timeoutMinutes",
];
/** The fields where a blank text or `default` stands for none. */
const OWN = ["model", "effort", "repo"];

const refused = (message: string, param: string) => new Refusal("invalid_request", message, param);
const defined = (fields: JsonObject) => Object.fromEntries(Object.entries(fields).filter(([, value]) => value !== undefined)) as JsonObject;

function checkTimes(when: JsonObject): JsonObject {
  const minutes = Number(when.minutes);
  if (when.kind === "interval" && !(minutes >= 10 && minutes <= 10_080)) throw refused("An interval is 10 minutes to one week.", "when");
  if (when.kind !== "weekly") return when;
  const days = [...new Set(when.days as number[])].sort();
  if (days.length === 0 || days.some((day) => day > 6) || Number(when.minute) >= 1440) {
    throw refused("Choose at least one day, and a time of it.", "when");
  }
  return { ...when, days };
}

/** `schedule` as it is kept, or why it may not be. */
function checked(schedule: JsonObject, prompt: string): JsonObject {
  if (!AGENTS.includes(String(schedule.agent))) throw startRefused("agent");
  if (!MODES.includes(String(schedule.mode))) throw startRefused("mode");
  if (schedule.provider !== "nexus" && !String(schedule.provider).startsWith("subscription:")) throw startRefused("provider");
  if (prompt === "") throw refused("Give the schedule a prompt.", "prompt");
  const [runs, timeout] = [Number(schedule.runsPerDay), Number(schedule.timeoutMinutes ?? 0)];
  if (!(runs >= 1 && runs <= 48)) throw refused("A schedule runs 1 to 48 times a day.", "runsPerDay");
  if (timeout > 1440) throw refused("A run's time limit is 1 to 1440 minutes.", "timeoutMinutes");
  if (!["skip", "queue", "allow"].includes(String(schedule.overlap))) throw refused("An overlap is skip, queue or allow.", "overlap");
  const when = checkTimes(schedule.when as JsonObject);
  const none = OWN.filter((field) => ["", "default"].includes(String(schedule[field] ?? "").trim()));
  if (timeout === 0) none.push("timeoutMinutes");
  const title = String(schedule.title).trim() || prompt.split("\n")[0];
  const kept = Object.entries({ ...schedule, title, when }).filter(([field]) => !none.includes(field));
  return Object.fromEntries(kept) as JsonObject;
}

/** The first time after `now`. The fake's computer is in UTC. */
function next(when: JsonObject, now: number): number | undefined {
  if (when.kind === "interval") return now + Number(when.minutes) * MINUTE;
  if (when.kind !== "weekly") return undefined;
  const midnight = now - (now % DAY);
  const times = [0, 1, 2, 3, 4, 5, 6, 7].map((day) => midnight + day * DAY + Number(when.minute) * MINUTE);
  return times.find((at) => at > now && (when.days as number[]).includes(new Date(at).getUTCDay()));
}

export class FakeSchedules {
  private counter = 100;

  constructor(
    private readonly all: SetupSchedule[],
    private readonly now: () => string,
    private readonly projectName: (id: string) => string | undefined,
  ) {}

  list(): JsonObject[] {
    return this.all.map(({ schedule }) => this.seen(schedule));
  }

  private seen(schedule: JsonObject): JsonObject {
    const { projectName: _, ...rest } = schedule;
    const projectName = this.projectName(String(schedule.project));
    return projectName === undefined ? rest : { ...rest, projectName };
  }

  private kept(id: Json | undefined): SetupSchedule {
    const kept = this.all.find(({ schedule }) => schedule.id === id);
    if (!kept) throw refused("That schedule no longer exists.", "schedule");
    return kept;
  }

  /** A schedule that this computer may run. */
  private own(id: Json | undefined): SetupSchedule {
    const kept = this.kept(id);
    if (kept.schedule.newer === true || kept.schedule.movedToBot !== undefined) {
      throw refused("This Nexus can only turn it off or delete it.", "schedule");
    }
    return kept;
  }

  /** Whether it is on, with the time that follows from it. */
  private timed(schedule: JsonObject): JsonObject {
    const { nextRunAt: _, waitsForPerson: __, ...rest } = schedule;
    const at = schedule.enabled === true ? next(schedule.when as JsonObject, Date.parse(this.now())) : undefined;
    return {
      ...rest,
      ...(at !== undefined && { nextRunAt: new Date(at).toISOString() }),
      ...(schedule.createdBy !== undefined && schedule.enabled !== true && { waitsForPerson: true }),
    };
  }

  get({ schedule: id }: JsonObject): JsonObject {
    const { schedule, prompt } = this.kept(id);
    return { schedule: this.seen(schedule), prompt };
  }

  add(args: JsonObject): JsonObject {
    if (this.projectName(String(args.project)) === undefined) throw startRefused("project");
    const asked = Object.fromEntries(FIELDS.map((field) => [field, args[field]])) as JsonObject;
    const prompt = String(args.prompt).trim();
    const schedule = checked({ ...DEFAULTS, ...defined(asked) }, prompt);
    const id = `sc_${this.counter++}`;
    const kept = { schedule: this.timed({ id, ...schedule, runs: [], createdAt: this.now() }), prompt };
    this.all.push(kept);
    return { schedule: this.seen(kept.schedule) };
  }

  update({ schedule: id, prompt: asked, ...rest }: JsonObject): JsonObject {
    const change = defined(Object.fromEntries(FIELDS.map((field) => [field, rest[field]])) as JsonObject);
    if (change.enabled === false && Object.keys(change).length === 1 && asked === undefined) {
      const kept = this.kept(id);
      kept.schedule = this.timed({ ...kept.schedule, enabled: false });
      return { schedule: this.seen(kept.schedule) };
    }
    const kept = this.own(id);
    const before = kept.schedule;
    if (change.project !== undefined && this.projectName(String(change.project)) === undefined) throw startRefused("project");
    if (this.projectName(String(before.project)) === undefined && change.project === undefined) {
      throw refused("That project is no longer open.", "project");
    }
    const other = change.agent !== undefined && change.agent !== before.agent;
    const prompt = asked === undefined ? kept.prompt : String(asked).trim();
    const after = checked({ ...before, ...(other && { model: "", effort: "", provider: "nexus" }), ...change }, prompt);
    const moves = before.enabled !== after.enabled || JSON.stringify(before.when) !== JSON.stringify(after.when);
    kept.schedule = moves ? this.timed(after) : after;
    kept.prompt = prompt;
    return { schedule: this.seen(kept.schedule) };
  }

  remove({ schedule: id }: JsonObject): JsonObject {
    const kept = this.kept(id);
    if (kept.schedule.movedToBot !== undefined) throw refused("It runs as a local bot now.", "schedule");
    this.all.splice(this.all.indexOf(kept), 1);
    return {};
  }

  /** A removed project takes its schedules along. */
  without(project: Json | undefined): void {
    for (const kept of this.all.filter(({ schedule }) => schedule.project === project)) this.all.splice(this.all.indexOf(kept), 1);
  }

  /** The schedule to start a session of now. `ran` tells it the session. */
  run({ schedule: id }: JsonObject): SetupSchedule {
    return this.own(id);
  }

  ran(kept: SetupSchedule, session: string): void {
    const run = { at: this.now(), trigger: "now", status: "started", session };
    kept.schedule = { ...kept.schedule, runs: [run, ...(kept.schedule.runs as Json[])] };
  }

  webhook({ schedule: id, on }: JsonObject): JsonObject {
    const kept = this.own(id);
    const { webhook: _, ...rest } = kept.schedule;
    kept.schedule = rest;
    if (on !== true) return {};
    const url = `http://127.0.0.1:47617/v1/schedules/${String(id)}/run`;
    kept.schedule = { ...rest, webhook: { url } };
    return { webhook: { url, token: `token-${this.counter++}` } };
  }
}

/** What an app that knows `told` misses, now that `now` is the case. */
export function schedulesChange(told: JsonObject[], now: JsonObject[]): JsonObject | undefined {
  const known = new Map(told.map((schedule) => [schedule.id, JSON.stringify(schedule)]));
  const schedules = now.filter((schedule) => known.get(schedule.id) !== JSON.stringify(schedule));
  const removed = told.map(({ id }) => id as Json).filter((id) => !now.some((schedule) => schedule.id === id));
  return schedules.length + removed.length === 0 ? undefined : { reset: false, schedules, removed };
}
