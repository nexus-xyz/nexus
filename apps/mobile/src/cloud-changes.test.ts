import type { Transport } from "@nexus/kit/protocol/client";
import { expect, it, vi } from "vitest";
import { cloudChanges } from "./cloud-changes";
import { CloudSteer } from "./cloud-steer";
import { SessionCalls } from "./core-session-calls";

type Answer = { ok: unknown } | { error: { type: string; code: string; message: string; nexus?: unknown } };
type Sent = { call: string; args: Record<string, unknown> };

const LIMITS = { frameBytes: 1_048_576, pingAfterMs: 30_000, closeAfterMs: 60_000, reconnectMinMs: 1_000, reconnectMaxMs: 30_000 };
const refusal = (code: string, message = "No.", nexus?: unknown): Answer => ({ error: { type: "invalid_request_error", code, message, nexus } });

/** A Gateway that answers each call as `answer` says, and counts the streams to the session's machine. */
function phone(answer: (sent: Sent) => Answer, { features = ["sessions", "fullWorkspace"], open = true } = {}) {
  const sent: Sent[] = [];
  let closed = 0;
  const transport: Transport = {
    open(app) {
      queueMicrotask(() => open ? app.open() : app.closed());
      return {
        send(text) {
          const { hello, id, call, args } = JSON.parse(text) as Sent & { hello?: unknown; id: number };
          const reply = (value: unknown) => queueMicrotask(() => app.text(JSON.stringify(value)));
          if (hello) return reply({ hello: { protocol: 2, server: { kind: "gateway", version: "1", connection: "c" }, features, limits: LIMITS } });
          sent.push({ call, args });
          reply({ id, ...answer({ call, args }) });
        },
        close() { closed++; },
      };
    },
  };
  const connect = vi.fn(() => { throw new Error("To the machine."); });
  const machine = vi.fn(async () => ({ id: "cm_1", hostOnline: true, state: "ready" }) as never);
  const never = vi.fn() as never;
  const core = {
    sendCloudSessionMessage: never, answerCloudSession: never, stopCloudSession: never, wakeCloudMachine: never,
    cloudMachine: machine, cloudMachineConnect: connect,
  };
  const steer = new CloudSteer(core as never, never, async () => undefined, (session) => new SessionCalls(session, { transport, token: "t", version: "1" }));
  return { steer, sent, connect, closed: () => closed };
}

const target = { sessionId: "cs_1", machineId: "cm_1", threadId: "t_1" };
const git = {
  repository: true, folder: "/work", branch: "feature", baseBranch: "origin/main", recordedTurns: [7],
  uncommitted: { files: 1, added: 1, removed: 0 }, commits: [{ id: "0123456789abcdef", subject: "Add it", author: "A", at: "2026-12-23T00:00:00Z" }],
};
const TO_MACHINE = "To the machine.";

it("reads every page of a session's changes from Gateway, and opens no stream to its machine", async () => {
  const pages = [
    { diffs: [{ file: { path: "a.ts", status: "modified", added: 1, removed: 1 },
      hunks: [{ oldStart: 3, oldLines: 1, newStart: 3, newLines: 2, heading: "fn a", lines: ["-old", "+new", "\\ No newline at end of file"] }] }], next: "p2" },
    { diffs: [{ file: { path: "c.png", from: "b.png", status: "renamed", added: 0, removed: 0, binary: true }, hunks: [] }] },
  ];
  const { steer, sent, connect } = phone(({ call, args }) => ({ ok: call === "getSessionGit" ? git : pages[args.cursor ? 1 : 0] }));
  const changes = await cloudChanges(steer, target).read();
  expect(changes).toMatchObject({ git: { branch: "feature", repos: null, uncommitted: { files: 1 } }, base: "origin/main", truncated: false });
  expect(changes.files).toEqual([
    { path: "a.ts", added: 1, removed: 1, headers: [], hunks: [{ header: "@@ -3 +3,2 @@ fn a", lines: [
      { kind: "remove", text: "-old" }, { kind: "add", text: "+new" }, { kind: "context", text: "\\ No newline at end of file" },
    ] }] },
    { path: "c.png", added: 0, removed: 0, headers: ["rename from b.png", "rename to c.png", "Binary file"], hunks: [] },
  ]);
  expect(sent.map(({ call, args }) => [call, args.session, args.against])).toEqual([
    ["getSessionGit", "cs_1", undefined], ["listSessionDiffs", "cs_1", { kind: "session" }], ["listSessionDiffs", "cs_1", { kind: "session" }],
  ]);
  expect(connect).not.toHaveBeenCalled();
});

it("compares with the last commit when no turn was recorded, and asks for no diff outside a repository", async () => {
  const { steer, sent } = phone(({ call }) => ({ ok: call === "getSessionGit" ? { ...git, recordedTurns: [] } : { diffs: [] } }));
  await cloudChanges(steer, target).read();
  expect(sent.at(-1)!.args.against).toEqual({ kind: "head" });
  const folder = phone(() => ({ ok: { repository: false, folder: "/work", repositories: [{ path: "api" }] } }));
  expect((await cloudChanges(folder.steer, target).read()).git.repos).toHaveLength(1);
  expect(folder.sent.map(({ call }) => call)).toEqual(["getSessionGit"]);
});

it("commits, then pushes, and names the commit", async () => {
  const { steer, sent, connect } = phone(() => ({ ok: git }));
  expect(await cloudChanges(steer, target).commit("Add it", true)).toBe("0123456");
  expect(sent.map(({ args }) => args.action)).toEqual([{ kind: "commit", message: "Add it" }, { kind: "push" }]);
  expect(sent[0]!.args.idempotencyKey).not.toBe(sent[1]!.args.idempotencyKey);
  expect(connect).not.toHaveBeenCalled();
});

it("pushes older commits when there is nothing to commit, and shows git's own words", async () => {
  const nothing = refusal("git_failed", "Git did not do this.", { output: "Nothing to commit." });
  const isCommit = ({ args }: Sent) => (args.action as { kind: string }).kind === "commit";
  const older = phone((sent) => isCommit(sent) ? nothing : { ok: git });
  expect(await cloudChanges(older.steer, target).commit("Add it", true)).toBe("0123456");
  await expect(cloudChanges(older.steer, target).commit("Add it", false)).rejects.toThrow("Nothing to commit.");
  const rejected = phone((sent) => isCommit(sent) ? { ok: git } : refusal("git_failed", "Git did not do this.", { output: "! [rejected] main" }));
  await expect(cloudChanges(rejected.steer, target).commit("Add it", true)).rejects.toThrow("! [rejected] main");
});

it("never commits twice when only the push has no way", async () => {
  const { steer, connect } = phone(({ args }) => (args.action as { kind: string }).kind === "commit" ? { ok: git } : refusal("host_offline"));
  await expect(cloudChanges(steer, target).commit("Add it", true)).rejects.toThrow("The commit is made, and the push did not start.");
  expect(connect).not.toHaveBeenCalled();
});

it("opens a pull request through Gateway", async () => {
  const { steer, sent } = phone(() => ({ ok: { url: "https://example.invalid/a/b/pull/7", number: 7 } }));
  expect(await cloudChanges(steer, target).openPull("Add it", "Why")).toBe("https://example.invalid/a/b/pull/7");
  expect(sent[0]).toMatchObject({ call: "openSessionPullRequest", args: { session: "cs_1", title: "Add it", body: "Why" } });
});

it.each([
  ["a Gateway that does not serve the whole folder", { features: ["sessions", "workspace"] }, () => ({ ok: git })],
  ["a Gateway that the phone cannot reach this way", { open: false }, () => ({ ok: git })],
  ["a machine that sleeps", {}, () => refusal("host_offline")],
  ["a session of someone else", {}, () => ({ ok: { ...git, folder: null } })],
] as const)("goes to the machine for %s", async (_, options, answer) => {
  const { steer, connect } = phone(answer, options as never);
  await expect(cloudChanges(steer, target).read()).rejects.toThrow(TO_MACHINE);
  expect(connect).toHaveBeenCalledTimes(1);
});

it("goes to the machine for a session that Gateway did not start", async () => {
  const { steer, sent, connect } = phone(() => ({ ok: git }));
  await expect(cloudChanges(steer, { ...target, sessionId: null }).read()).rejects.toThrow(TO_MACHINE);
  await expect(steer.rename({ ...target, sessionId: null }, "New")).rejects.toThrow(TO_MACHINE);
  expect(sent).toEqual([]);
  expect(connect).toHaveBeenCalledTimes(2);
});

it("renames through Gateway without the machine, and closes its connection with the screen", async () => {
  const { steer, sent, connect, closed } = phone(() => ({ ok: {} }));
  await steer.rename(target, "New name");
  expect(sent).toEqual([{ call: "updateSession", args: { session: "cs_1", title: "New name", idempotencyKey: expect.any(String) } }]);
  expect(connect).not.toHaveBeenCalled();
  steer.dispose();
  expect(closed()).toBe(1);
});

it("says a rename that was refused, and asks the machine when Gateway has no such call", async () => {
  await expect(phone(() => refusal("invalid_request", "Too long.")).steer.rename(target, "x")).rejects.toThrow("Too long.");
  await expect(phone(() => refusal("unknown_call")).steer.rename(target, "x")).rejects.toThrow(TO_MACHINE);
});
