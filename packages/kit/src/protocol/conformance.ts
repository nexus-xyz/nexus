// The conformance runner: plays the scenarios in crates/nexus-protocol/conformance against a server. The Rust runner
// (crates/nexus-protocol/src/conformance.rs) reads the same files the same way. Wildcards in an expected frame:
// "$any", "$absent", "$string", "$number", "$object", "$time", "$save:name" (keep the value) and "$var:name" (a kept
// value, in a sent or an expected frame). An expected object matches when each of its fields matches.

export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };
export type JsonObject = { [key: string]: Json };

export type Need =
  | "clock"
  | "engine"
  | "backpressure"
  | "limits"
  | "workspace"
  | "terminals"
  | "start"
  | "tools"
  | "thirdParty"
  | "guest"
  | "connectsOut"
  | "computer"
  | "ownComputer";

export interface SetupSession {
  row: JsonObject;
  events?: JsonObject[];
  /** The session's folder. Absent: an empty folder with a git repository. */
  workspace?: SetupWorkspace;
  terminals?: SetupTerminal[];
  tools?: SetupTool[];
  /** Remote control does not include it: it stays on its computer. */
  notIncluded?: boolean;
  /** The message it starts with. A server tells it until the session has an event. */
  firstMessage?: JsonObject;
}

/** A tool the session's agent has, and the app features it needs. */
export interface SetupTool {
  name: string;
  server?: string;
  requires?: string[];
}

/** A session's folder. With a repository, it is on branch `main`, with one commit and no upstream. */
export interface SetupWorkspace {
  /** The folder has a git repository. Absent: true. */
  repository?: boolean;
  /** The folders right inside that have a repository of their own. Only with no `repository`. */
  repositories?: string[];
  /** The `origin` of a repository, as GitHub's `owner/name`: the folder's own by "", or one of `repositories` by its name. */
  origins?: Record<string, string>;
  files?: Record<string, SetupFile>;
  /** Symbolic links: each path and its target, as the link holds it. */
  links?: Record<string, string>;
  /** Text files outside the folder, by their path from it, such as `../report.md`. */
  outside?: Record<string, string>;
}

/** What a file holds now (`text` or `base64`; neither: it was deleted) and what the last commit holds (`was`). */
export interface SetupFile {
  text?: string;
  base64?: string;
  was?: string;
  git?: "tracked" | "untracked" | "ignored";
}

/** A terminal the session has at the start. It runs, at 80 by 24. */
export interface SetupTerminal {
  id: string;
  kind: string;
  /** The whole command, of a shared one. */
  command?: string;
  state?: string;
  output?: string;
  /** What the agent typed in it so far. */
  agentInputs?: string[];
}

/** A schedule and its prompt. */
export interface SetupSchedule {
  schedule: JsonObject;
  prompt: string;
}

export interface Setup {
  token?: string;
  tokenExpiresMs?: number;
  queue?: number;
  /** Limits in place of the server's own, by their name in the hello. */
  limits?: Record<string, number>;
  sessions?: SetupSession[];
  /** The person's organizations. */
  orgs?: JsonObject[];
  /** The projects the person can see. */
  projects?: JsonObject[];
  /** The folders of some of `projects`, by project id, for a fake: a real engine has the person's own. */
  projectFolders?: Record<string, SetupWorkspace>;
  /** The person's cloud machines. */
  machines?: JsonObject[];
  /** The schedules of the engine's computer, for a fake: a real engine makes its own. */
  schedules?: SetupSchedule[];
  /** The agents of the server. */
  agents?: JsonObject[];
  /** The notes that agents saved on the computer, oldest first. Absent: shared memory was never on. */
  notes?: { text: string; place: JsonObject }[];
  start?: SetupStart;
  /** The server is a computer's engine that opened the connection itself. The scenario is Gateway. */
  connectsOut?: boolean;
}

/**
 * What new sessions follow. A start's field comes from the intent, then the project, then the person. Fields have
 * their names from the intent.
 */
export interface SetupStart {
  projects?: Record<string, JsonObject>;
  person?: JsonObject;
  /** The values there are for a field. `model` has a list for each agent, by the agent's id. */
  choices?: JsonObject;
  moreBases?: boolean;
  /** The values the organization allows, for the fields it limits. */
  policy?: Record<string, Json[]>;
  /** The values the person allows a third-party app, for the fields they limit. */
  app?: Record<string, Json[]>;
}

export type Step =
  | { send: JsonObject }
  | { expect: JsonObject }
  | { expectClose: number }
  | { expectQuiet: null }
  | { reconnect: null }
  | { advance: number }
  | { emit: JsonObject }
  | { emitDelta: JsonObject }
  | { pause: null }
  | { resume: null };

export interface Scenario {
  name: string;
  about: string;
  covers: string[];
  needs?: Need[];
  setup?: Setup;
  steps: Step[];
}

/** What the app reads next: a frame, the server's close, or nothing. */
export type Received = { frame: JsonObject } | { closed: number } | { quiet: true };

/** A server a scenario runs against, one step at a time. A target that waits answers with promises. */
export interface Target {
  /** Values a scenario can name with "$var:", such as a real server's `token`. The fake needs none. */
  vars?(): Vars;
  setup(setup: Setup): void | Promise<void>;
  /** Opens a new connection, closing the current one first. */
  connect(): void | Promise<void>;
  send(frame: JsonObject): void | Promise<void>;
  receive(): Received | Promise<Received>;
  advance(ms: number): void | Promise<void>;
  emit(emit: JsonObject): void | Promise<void>;
  emitDelta(delta: JsonObject): void | Promise<void>;
  pause(): void | Promise<void>;
  resume(): void | Promise<void>;
}

export type Vars = Map<string, Json>;

const isObject = (value: Json | undefined): value is JsonObject =>
  typeof value === "object" && value !== null && !Array.isArray(value);

/** `frame` with each "$var:name" replaced by its kept value. */
export function substitute(frame: Json, vars: Vars): Json {
  if (typeof frame === "string" && frame.startsWith("$var:")) return vars.get(frame.slice(5)) ?? frame;
  if (Array.isArray(frame)) return frame.map((item) => substitute(item, vars));
  if (isObject(frame)) return Object.fromEntries(Object.entries(frame).map(([k, v]) => [k, substitute(v, vars)]));
  return frame;
}

const RFC3339 = /^\d{4}-\d{2}-\d{2}[Tt]\d{2}:\d{2}:\d{2}(\.\d+)?([Zz]|[+-]\d{2}:\d{2})$/;

function wildcard(pattern: string, actual: Json | undefined, vars: Vars): string | null | undefined {
  if (pattern.startsWith("$save:")) {
    if (actual === undefined) return "a value to keep";
    vars.set(pattern.slice(6), actual);
    return null;
  }
  const checks: Record<string, [string, (value: Json | undefined) => boolean]> = {
    $any: ["a value", (v) => v !== undefined],
    $absent: ["no value", (v) => v === undefined || v === null],
    $string: ["a string", (v) => typeof v === "string"],
    $number: ["a number", (v) => typeof v === "number"],
    $object: ["an object", (v) => isObject(v)],
    $time: ["an RFC 3339 time", (v) => typeof v === "string" && RFC3339.test(v)],
  };
  const check = checks[pattern];
  if (!check) return undefined;
  return check[1](actual) ? null : check[0];
}

/** Whether `actual` matches `expected`, keeping each "$save:" value. Throws on a mismatch, naming where. */
export function matches(expected: Json, actual: Json | undefined, vars: Vars, at = "$"): void {
  const show = (value: Json | undefined) => (value === undefined ? "nothing" : JSON.stringify(value));
  if (typeof expected === "string") {
    const want = wildcard(expected, actual, vars);
    if (want === null) return;
    if (want !== undefined) throw new Error(`${at}: expected ${want}, got ${show(actual)}`);
  }
  if (actual === undefined) throw new Error(`${at}: expected ${JSON.stringify(expected)}, got nothing`);
  if (isObject(expected) && isObject(actual)) {
    for (const [key, value] of Object.entries(expected)) matches(value, actual[key], vars, `${at}.${key}`);
    return;
  }
  if (Array.isArray(expected) && Array.isArray(actual)) {
    if (expected.length !== actual.length) {
      throw new Error(`${at}: expected ${expected.length} items, got ${actual.length}`);
    }
    expected.forEach((value, index) => matches(value, actual[index], vars, `${at}[${index}]`));
    return;
  }
  if (expected !== actual) throw new Error(`${at}: expected ${JSON.stringify(expected)}, got ${show(actual)}`);
}

/** Plays a scenario against a target. Rejects at the first step that does not match, naming it. */
export async function run(scenario: Scenario, target: Target): Promise<void> {
  const vars: Vars = target.vars?.() ?? new Map();
  await target.setup(scenario.setup ?? {});
  await target.connect();
  for (const [index, step] of scenario.steps.entries()) {
    const fail = (message: string) => new Error(`${scenario.name} step ${index + 1}: ${message}`);
    if ("send" in step) await target.send(substitute(step.send, vars) as JsonObject);
    else if ("expect" in step) {
      const got = await target.receive();
      if (!("frame" in got)) throw fail(`expected ${JSON.stringify(step.expect)}, got ${JSON.stringify(got)}`);
      try {
        matches(substitute(step.expect, vars), got.frame, vars);
      } catch (error) {
        throw fail(`${(error as Error).message} in ${JSON.stringify(got.frame)}`);
      }
    } else if ("expectClose" in step) {
      for (;;) {
        const got = await target.receive();
        if ("frame" in got) continue;
        if ("closed" in got && got.closed === step.expectClose) break;
        throw fail(`expected close ${step.expectClose}, got ${JSON.stringify(got)}`);
      }
    } else if ("expectQuiet" in step) {
      const got = await target.receive();
      if (!("quiet" in got)) throw fail(`expected nothing, got ${JSON.stringify(got)}`);
    } else if ("reconnect" in step) await target.connect();
    else if ("advance" in step) await target.advance(step.advance);
    else if ("emit" in step) await target.emit(substitute(step.emit, vars) as JsonObject);
    else if ("emitDelta" in step) await target.emitDelta(substitute(step.emitDelta, vars) as JsonObject);
    else if ("pause" in step) await target.pause();
    else if ("resume" in step) await target.resume();
    else throw fail(`unknown step ${JSON.stringify(step)}`);
  }
}
