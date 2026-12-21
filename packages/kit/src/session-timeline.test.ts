import { describe, expect, it } from "vitest";
import { pendingCodeApprovals, sessionTimeline, type PrivateThread } from "./session-timeline";

const THREAD: PrivateThread = { localId: "t_local_1", title: "Fix the flaky retry test", projectName: "nexus", projectPath: "/Users/ana/code/nexus" };

describe("session timeline from stored events", () => {
  const open = (seq: number, event: Record<string, unknown>) => ({ seq, at: 1000 + seq, thread: THREAD, event: event as { kind: string } });

  it("reads the desktop's stored events into the shared timeline's events", () => {
    const timeline = sessionTimeline([
      open(0, { kind: "session", nexusSessionId: null, nativeId: "n", model: "claude-fable-5-1", via: "subscription", resumed: false }),
      open(1, { kind: "user", text: "Find the flake", images: [{ mediaType: "image/png", data: "iVBORw0KGgo=", name: "shot.png" }] }),
      open(2, { kind: "turnStart", turnId: "t1" }),
      open(3, { kind: "tool", id: "c1", name: "Bash", input: { command: "npm test" }, parent: null }),
      open(4, { kind: "toolResult", id: "c1", output: "1 failed", isError: true, truncated: false }),
      open(5, { kind: "text", id: "m1", text: "The retry test races the clock.", parent: null }),
      open(6, { kind: "turnEnd", turnId: "t1", status: "completed", costUsd: 0.42, durationMs: 9000, error: null }),
      open(8, { kind: "commands", commands: ["review"] }),
      open(9, { kind: "somethingNew", text: "skipped" }),
    ]);
    expect(timeline.model).toBe("claude-fable-5-1");
    expect(timeline.images).toEqual([{ id: "sync_1_0", mediaType: "image/png", data: "iVBORw0KGgo=", name: "shot.png" }]);
    expect(timeline.events).toEqual([
      { kind: "user", text: "Find the flake", images: ["sync_1_0"], at: 1001 },
      { kind: "turnStart", turnId: "t1", at: 1002 },
      { kind: "tool", id: "c1", name: "Bash", input: { command: "npm test" }, at: 1003 },
      { kind: "toolResult", id: "c1", output: "1 failed", isError: true, truncated: false, at: 1004 },
      { kind: "text", id: "m1", text: "The retry test races the clock.", at: 1005 },
      { kind: "turnEnd", turnId: "t1", status: "completed", costUsd: 0.42, durationMs: 9000, at: 1006 },
    ]);
  });

  it("shows queued prompts as edited, leaves out those taken back and a linked session's messages", () => {
    // The queue names a message by its stored number, which starts at 1.
    const timeline = sessionTimeline([
      open(0, { kind: "user", text: "first" }),
      open(1, { kind: "user", text: "taken back" }),
      open(2, { kind: "user", text: "draft" }),
      open(3, { kind: "queueCancel", seq: 2 }),
      open(4, { kind: "queueEdit", seq: 3, text: "edited" }),
      open(5, { kind: "user", text: "from a linked session", from: { threadId: "x", title: "y" } }),
    ]);
    expect(timeline.events.map((event) => (event.kind === "user" ? event.text : event.kind))).toEqual(["first", "edited"]);
  });

  it("leaves out a field of the wrong type and an event missing what it needs", () => {
    const timeline = sessionTimeline([
      open(0, { kind: "text", id: 5, text: "kept, without its id" }),
      open(1, { kind: "tool", name: "Bash" }),
      open(2, { kind: "turnEnd", status: "weird" }),
      open(3, { kind: "usage", model: "m", inputTokens: "1" }),
    ]);
    expect(timeline.events).toEqual([{ kind: "text", text: "kept, without its id", at: 1000 }]);
  });
});

describe("pending approvals", () => {
  it("offers only unresolved approvals from the latest turn, including a sub-agent's request", () => {
    const old = { kind: "approval", requestId: "old", tool: "Bash", input: { command: "pwd" } } as const;
    const first = { kind: "approval", requestId: "first", tool: "Bash", input: { command: "ls" } } as const;
    const question = { kind: "approval", requestId: "question", tool: "AskUserQuestion", parent: "task_1", input: { questions: [{ question: "Where?" }] } } as const;
    expect(pendingCodeApprovals([old, { kind: "turnEnd", status: "completed" }, { kind: "turnStart" }, first, question, { kind: "user", text: "A message queued while you wait" }, { kind: "approvalResolved", requestId: "first", decision: "deny" }])).toEqual([question]);
    expect(pendingCodeApprovals([question, { kind: "turnEnd", status: "interrupted" }])).toEqual([]);
  });
});
