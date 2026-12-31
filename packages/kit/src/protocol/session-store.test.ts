// Plays the Rust store's fixtures (crates/nexus-session-store/fixtures/README.md) against the TypeScript store.
import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { SessionPush } from "./client";
import { AccountList, type Applied, SessionList, SessionStore } from "./session-store";
import { AGENT_CATALOG } from "../agent-setup";
import { promptOf, SIGN_IN_SERVICES, signInOf } from "./store/prompts";
import type { AccountChanged, ErrorObject, SessionRow } from "./types";

type Push = SessionPush | { event: "subscriptionEnded"; payload: { error: ErrorObject } };

interface Step {
  push?: Push;
  watchAgain?: null;
  reset?: null;
  applied?: Applied;
  expect?: Record<string, unknown>;
}

interface Case {
  name: string;
  steps: Step[];
}

const PARTS: Record<string, (store: SessionStore) => unknown> = {
  seqs: (store) => store.events.map(({ seq }) => seq),
  after: (store) => store.after,
  phase: ({ phase }) => (phase.kind === "ended" ? phase.error.code : phase.kind),
  partials: (store) => store.partials.map(({ id, text }) => [id, text]),
  partialKinds: (store) => store.partials.map(({ kind }) => kind ?? null),
  questions: (store) => store.prompts[0]?.questions,
  prompts: (store) => store.prompts.map(({ requestId }) => requestId),
  asks: (store) => store.prompts.map(({ kind, feature }) => [kind, feature ?? null]),
  summaries: (store) => store.prompts.map(({ summary }) => summary),
  options: (store) => store.prompts[0]?.options.map(({ decision }) => decision),
  turn: (store) => store.currentTurn?.id ?? null,
  queue: (store) => store.queue?.map(({ text }) => text) ?? null,
  requests: (store) => store.requests?.map(({ id }) => id) ?? null,
  actions: (store) => store.actions.map(({ run }) => run),
  firstMessage: (store) => store.firstMessage?.text ?? null,
  turns: (store) => store.turns.map(({ id, state }) => [id, state]),
};

function apply(store: SessionStore, push: Push): Applied {
  if (push.event !== "subscriptionEnded") return store.apply(push);
  if (store.phase.kind === "ended") return "unchanged";
  store.end(push.payload.error);
  return "changed";
}

function play({ steps }: Case): void {
  const store = new SessionStore("cs_a");
  steps.forEach((step, index) => {
    const applied = step.push && apply(store, step.push);
    if ("watchAgain" in step) store.watchAgain();
    if ("reset" in step) store.reset();
    if (step.applied) expect(applied, `step ${index + 1}`).toBe(step.applied);
    for (const [name, want] of Object.entries(step.expect ?? {})) {
      const part = PARTS[name];
      if (!part) throw new Error(`the store has no part ${name}`);
      expect(part(store), `step ${index + 1}, ${name}`).toEqual(want);
    }
  });
}

const DIR = new URL("../../../../crates/nexus-session-store/fixtures/", import.meta.url);

describe.each(readdirSync(fileURLToPath(DIR)).filter((name) => name.endsWith(".json")))("%s", (file) => {
  const cases = JSON.parse(readFileSync(new URL(file, DIR), "utf8")) as Case[];
  it.each(cases.map((one) => [one.name, one] as const))("%s", (_name, one) => play(one));
});

describe("a sign-in's prompt", () => {
  it("knows every agent by its own name, and takes no other", () => {
    const names = AGENT_CATALOG.map(({ agent, name }) => [agent, agent === "codex" ? "ChatGPT" : name]);
    expect([...SIGN_IN_SERVICES]).toEqual([...names, ["nexus", "Nexus"]]);
    const noticeKind = { type: "signInWait", requestId: "signin_tu_1", agent: "another" };
    expect(signInOf({ kind: "notice", text: "Sign in at example.com.", noticeKind })).toBeUndefined();
  });
});

// The Rust cases are in crates/nexus-protocol/src/prompt_events_tests.rs.
describe("an approval's prompt", () => {
  const ask = (tool: string, input: unknown, raws: unknown[] = [], description: string | null = null) =>
    promptOf("r", { kind: "approval", tool, input, description, suggestions: raws.map((raw) => ({ raw })) });
  const decisions = (...raws: unknown[]) => ask("Bash", {}, raws).options.map(({ decision }) => decision);

  it("says in one short line what the agent wants", () => {
    expect(ask("Bash", { command: "npm\n  test" }).summary).toBe("Run `npm test`");
    expect(ask("Edit", { file_path: "src/a.rs" }).summary).toBe("Edit src/a.rs");
    expect(ask("WebFetch", { url: "https://example.com" }).summary).toBe("WebFetch");
    expect(ask("Bash", { command: "ls" }, [], "List\nthe files").summary).toBe("List the files");
    expect(ask("", null).summary).toBe("The agent waits for an answer.");
    expect([...ask("Bash", { command: "😀".repeat(500) }).summary]).toHaveLength(201);
    const question = ask("AskUserQuestion", { questions: [{ question: "Which one?" }] });
    expect(question).toMatchObject({ kind: "question", summary: "Which one?", options: [{ label: "Answer" }, { label: "Deny" }] });
  });

  it("offers the session only with a rule that ends with it", () => {
    const session = { type: "addRules", destination: "session", behavior: "allow" };
    const saved = { ...session, destination: "localSettings" };
    const denied = { ...session, behavior: "deny" };
    const mode = (name: string) => ({ type: "setMode", mode: name, destination: "session" });
    expect(decisions(saved, denied, mode("bypassPermissions"))).toEqual(["allow", "deny"]);
    for (const raw of ["acceptForSession", session, mode("acceptEdits")]) {
      expect(decisions(saved, raw)).toEqual(["allow", "allowSession", "deny"]);
    }
  });
});

// The Rust cases are in crates/nexus-session-store/src/lists.rs.
describe("a list", () => {
  const page = (reset: boolean, more: boolean, orgs: [string, string][], removedOrgs: string[] = []) =>
    ({ reset, more, orgs: orgs.map(([id, name]) => ({ id, name })), removedOrgs }) as AccountChanged;
  const names = (list: AccountList) => list.orgs.map(({ name }) => name);

  it("shows its pages only when the last one is here", () => {
    const list = new AccountList();
    expect(list.apply(page(true, true, [["a", "A"]]))).toBe(false);
    expect(list.loaded).toBe(false);
    expect(list.apply(page(true, false, [["b", "B"]]))).toBe(true);
    expect(list.loaded).toBe(true);
    expect(names(list)).toEqual(["A", "B"]);
    expect(list.apply(page(false, false, [["b", "B2"], ["c", "C"]], ["a"]))).toBe(true);
    expect(names(list)).toEqual(["B2", "C"]);
    expect(list.apply(page(false, false, [["c", "C"]], ["x"]))).toBe(false);
  });

  it("drops the pages of an old watch, and shows the old list meanwhile", () => {
    const list = new AccountList();
    list.apply(page(true, false, [["a", "A"]]));
    list.watchAgain();
    list.apply(page(true, true, [["old", "Old"]]));
    list.watchAgain();
    expect(names(list)).toEqual(["A"]);
    list.apply(page(true, false, [["b", "B"]]));
    expect(names(list)).toEqual(["B"]);
  });

  it("keeps the rows that say the same, and compares only the ones that came", () => {
    const list = new SessionList();
    const row = (id: string, title = id) => ({ id, title, where: { kind: "cloud", machine: "cm_1" }, listing: { pinned: false } }) as SessionRow;
    const push = (rows: SessionRow[], reset = false) => list.apply({ reset, more: false, rows, removed: [] });
    const guarded = row("a");
    push([guarded, row("b"), row("c")], true);
    const before = list.rows;
    // The same words in new objects, with their fields in another order.
    const { id, ...rest } = row("b");
    expect(push([{ ...rest, id } as SessionRow])).toBe(false);
    expect(list.rows).toBe(before);

    // Nothing reads a row that did not come.
    Object.defineProperty(guarded, "title", { enumerable: true, get: () => expect.unreachable("it read another row") });
    expect(push([row("b", "B2")])).toBe(true);
    expect(list.rows.map((kept, index) => kept === before[index])).toEqual([true, false, true]);
    Object.defineProperty(guarded, "title", { enumerable: true, value: "a" });

    // The whole list again, after a reconnect: what did not change is still the same object.
    const shown = list.rows;
    list.watchAgain();
    expect(push([row("a"), row("b", "B2"), row("c")], true)).toBe(false);
    expect(list.rows).toBe(shown);
    list.watchAgain();
    expect(push([row("a"), row("c", "C2")], true)).toBe(true);
    expect(list.rows.map((kept) => shown.includes(kept))).toEqual([true, false]);
  });
});

it("starts after the events an app keeps elsewhere, and from 0 again after a reset", () => {
  const store = new SessionStore("s_1", 40);
  expect(store.after).toBe(40);
  const event = (seq: number) => ({ seq, at: "2026-12-22T10:00:00Z", event: { kind: "notice", text: `${seq}` } });
  expect(store.apply({ event: "sessionEvents", payload: { session: "s_1", events: [event(40), event(41)] } })).toBe("changed");
  expect(store.events.map(({ seq }) => seq)).toEqual([41]);
  expect(store.apply({ event: "sessionEvents", payload: { session: "s_1", events: [event(43)] } })).toBe("watchAgain");
  store.reset();
  expect(store.after).toBe(0);
});
