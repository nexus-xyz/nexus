// The fake server's start resolver: from an intent and the scenario's settings to `{start, choices}`. The twin of
// crates/nexus-protocol-fake/src/start.rs.
import type { Json, JsonObject, SetupStart } from "./conformance";
import { Refusal } from "./fake-refusal";

/** The provider that is the agent's own plan. */
const planOf = (agent: Json) => `subscription:${String(agent)}:own`;

/** The start with the plan account that pays for it. `accountsOf` gives an agent's accounts. */
export function startOf(setup: SetupStart, intent: JsonObject, thirdParty: boolean, accountsOf: (agent: Json) => JsonObject[]): { start: Start; choices: JsonObject } {
  const named = intent.planAccount ?? null;
  if (named !== null) {
    // An id says nothing of its agent: the empty one is each agent's own sign-in.
    const agent = intent.agent ?? null;
    if (agent === null || (intent.provider ?? planOf(agent)) !== planOf(agent)) throw refused("planAccount");
    intent = { ...intent, provider: planOf(agent) };
  }
  const answer = resolveStart(setup, intent, thirdParty);
  const agent = answer.start.agent?.value ?? null;
  answer.start.planAccount = { value: null, from: "default" };
  if (answer.start.provider?.value !== planOf(agent)) return answer;
  const accounts = accountsOf(agent);
  if (named !== null) {
    const account = accounts.find((account) => account.id === named);
    if (!account || account.state === "signedOut") throw refused("planAccount");
    answer.start.planAccount = { value: named, from: "asked" };
    return answer;
  }
  const id = accounts.find((account) => account.starts === true)?.id ?? null;
  answer.start.planAccount = { value: id, from: id ? "person" : "default" };
  return answer;
}

/** The fields with a list of choices, `agent` before `model`, whose list depends on it. */
const LISTED = ["where", "agent", "model", "effort", "mode", "provider", "worktree", "base"];

type Start = Record<string, { value: Json; from: string }>;

export function refused(field: string): Refusal {
  return new Refusal("start_refused", `A new session may not use this ${field}.`, field);
}

function resolveStart(setup: SetupStart, intent: JsonObject, thirdParty: boolean): { start: Start; choices: JsonObject } {
  const project = intent.project ?? null;
  const settings = setup.projects?.[String(project)];
  if (project !== null && !settings) throw refused("project");
  const sources: [string, JsonObject][] = [["person", setup.person ?? {}]];
  if (settings) sources.unshift(["project", settings]);
  const start: Start = {};
  const choices: JsonObject = {};
  const has = (list: Json[], value: Json) => list.some((item) => JSON.stringify(item) === JSON.stringify(value));
  for (const field of LISTED) {
    // With no project there is no repository, so no worktree and no branch.
    const none: Record<string, Json[]> = project === null ? { worktree: [false], base: [] } : {};
    const known = none[field] ?? knownValues(setup, field, start);
    const limits = [setup.policy?.[field], thirdParty ? setup.app?.[field] : undefined];
    const allowed = known.filter((value) => limits.every((limit) => !limit || has(limit, value)));
    // Any branch of the repository can be a base, also one that the list has no room for.
    const may = (value: Json) => has(allowed, value) || (field === "base" && setup.moreBases === true);
    const asked = intent[field] ?? null;
    const noFolder = field === "base" && start.worktree?.value !== true;
    if (asked !== null) {
      // A branch to start from means nothing in the project's own folder.
      if (noFolder || !may(asked)) throw refused(field);
      start[field] = { value: asked, from: "asked" };
    } else {
      const named = noFolder ? [] : sources.flatMap(([from, map]) => (field in map ? [{ value: map[field] as Json, from }] : []));
      const limited = named.some(({ value }) => has(known, value)) && allowed.length > 0;
      start[field] = named.find(({ value }) => may(value)) ?? (limited ? { value: allowed[0] as Json, from: "policy" } : fallback(field));
    }
    choices[field] = allowed.map((value) => {
      if (field === "worktree") return value;
      if (field !== "where") return { value, name: value };
      const place = value as JsonObject;
      return { value, name: place.machine ?? place.kind ?? null };
    });
  }
  for (const field of ["branch", "review"]) {
    const value = intent[field] ?? null;
    const nowhere = field === "branch" ? start.worktree?.value !== true : project === null;
    if (value !== null && nowhere) throw refused(field);
    start[field] = { value, from: value === null ? "default" : "asked" };
  }
  choices.moreBases = setup.moreBases === true && project !== null;
  return { start, choices };
}

function fallback(field: string): { value: Json; from: string } {
  const value = field === "worktree" ? false : field === "where" ? { kind: "local" } : null;
  return { value, from: "default" };
}

/** The values there are for a field. The models are those of the start's agent. */
function knownValues(setup: SetupStart, field: string, start: Start): Json[] {
  const list = setup.choices?.[field];
  const found = field === "model" ? (list as JsonObject | undefined)?.[String(start.agent?.value)] : list;
  return Array.isArray(found) ? found : [];
}
