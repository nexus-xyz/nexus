import type { SessionEvent } from "@nexus/kit";
import { cloudEventsToOpened } from "@nexus/kit/cloud-session-helpers";
import { syncedTimeline, type InlineImage } from "@nexus/kit/synced-timeline";
import { describe, expect, it } from "vitest";
import {
  checksWords,
  forwardedUrl,
  hasOutput,
  leftOut,
  MAX_SCREENSHOTS,
  needsEarlier,
  noPullWords,
  outputShown,
  plainSummary,
  serverIn,
  sessionOutput,
  sessionTab,
  tooLargeWords,
  updatedWords,
} from "./session-output";

let next = 0;
/** A tool call and its result, as a synced timeline has them. */
function call(name: string, input: Record<string, unknown>, output = "", extra: { isError?: boolean; images?: string[]; parent?: string; at?: number } = {}): SessionEvent[] {
  const id = `call_${next++}`;
  return [
    { kind: "tool", id, name, input, ...(extra.parent ? { parent: extra.parent } : {}) },
    { kind: "toolResult", id, output, ...(extra.isError ? { isError: true } : {}), ...(extra.images ? { images: extra.images } : {}), ...(extra.at ? { at: extra.at } : {}) },
  ] as SessionEvent[];
}
const bash = (command: string, output: string, extra: { isError?: boolean } = {}) => call("Bash", { command }, output, extra);
const turn = (...events: SessionEvent[][]): SessionEvent[] => [{ kind: "turnStart" }, ...events.flat()];
const end = (at = 1_000): SessionEvent => ({ kind: "turnEnd", status: "completed", at });
const answer = (text: string, at?: number): SessionEvent => ({ kind: "text", text, ...(at ? { at } : {}) });
const image = (id: string, data = `data-${id}`, name: string | null = null): InlineImage => ({ id, mediaType: "image/png", data, name });
const output = (events: SessionEvent[], images: InlineImage[] = []) => sessionOutput({ events, images });

describe("a session's output", () => {
  it("is empty for a session that only talked", () => {
    const out = output([{ kind: "user", text: "What does this repo do?" }, ...turn(), answer("It parses logs."), end()]);
    expect(out).toEqual({ summary: null, preview: null, screenshots: [], pr: null, changedFiles: 0, tooLarge: { screenshots: 0, events: 0 } });
    expect(hasOutput(out)).toBe(false);
  });

  it("puts the three together for a finished UI session", () => {
    const events = [
      { kind: "user", text: "Add a dark mode switch" } as SessionEvent,
      ...turn(
        call("Edit", { file_path: "/repo/src/settings.tsx", old_string: "a", new_string: "b" }, "ok"),
        call("Write", { file_path: "/repo/src/theme.ts", content: "x" }, "ok"),
        bash("npm run dev", "\x1b[32m  ➜  Local:   http://localhost:5173/\x1b[0m"),
        call("mcp__nexus_browser__browser_screenshot", { url: "http://localhost:5173/settings" }, '{"tab":1}', { images: ["sync_9_0"], at: 500 }),
        bash('gh pr create --title "Add a dark mode switch" --body "…"', "https://github.com/acme/web/pull/412\n"),
        [answer("Added a dark mode switch to Settings. It remembers the choice. The tests pass.", 900)],
      ),
      end(1_000),
    ];
    const out = output(events, [image("sync_9_0")]);
    expect(out.summary).toEqual({ text: "Added a dark mode switch to Settings. It remembers the choice. The tests pass.", at: 1_000 });
    expect(out.preview).toEqual({ url: "http://localhost:5173/", port: 5173, label: "localhost:5173" });
    expect(out.screenshots).toEqual([{ id: "sync_9_0", uri: "data:image/png;base64,data-sync_9_0", caption: "localhost:5173/settings", at: 500 }]);
    expect(out.pr).toEqual({ url: "https://github.com/acme/web/pull/412", repo: "acme/web", number: 412, title: "Add a dark mode switch", state: "open", checks: null });
    expect(out.changedFiles).toBe(2);
    expect(hasOutput(out)).toBe(true);
  });
});

describe("what changed", () => {
  it("is the last answer of the latest turn that edited a file", () => {
    const events = [
      ...turn(call("Edit", { file_path: "a.ts" }, "ok"), [answer("First change.")]), end(10),
      ...turn([answer("Just a question answered.")]), end(20),
      ...turn(call("Write", { file_path: "b.ts" }, "ok"), [answer("Thinking out loud."), answer("Second change.")]), end(30),
      ...turn([answer("Another chat turn.")]), end(40),
    ];
    expect(output(events).summary).toEqual({ text: "Second change.", at: 30 });
  });

  it("leaves out edits that failed, were denied, or a sub-agent made", () => {
    const denied: SessionEvent[] = [
      { kind: "tool", id: "d1", name: "Edit", input: { file_path: "x.ts" } },
      { kind: "approval", requestId: "r1", toolUseId: "d1", tool: "Edit" },
      { kind: "approvalResolved", requestId: "r1", decision: "deny" },
      { kind: "toolResult", id: "d1", output: "denied" },
    ];
    const events = [...turn(call("Edit", { file_path: "a.ts" }, "boom", { isError: true }), denied, call("Edit", { file_path: "c.ts" }, "ok", { parent: "task" }), [answer("Tried.")]), end()];
    const out = output(events);
    expect(out.summary).toBeNull();
    expect(out.changedFiles).toBe(0);
  });

  it("counts each file once", () => {
    const events = turn(call("Edit", { file_path: "a.ts" }, "ok"), call("Edit", { file_path: "a.ts" }, "ok"), call("NotebookEdit", { notebook_path: "n.ipynb" }, "ok"));
    expect(output(events).changedFiles).toBe(2);
  });

  it("is read from a turn that never ended when the session stopped", () => {
    const events = [{ kind: "user", text: "go" } as SessionEvent, ...call("Edit", { file_path: "a.ts" }, "ok"), answer("Partly done.", 77)];
    expect(output(events).summary).toEqual({ text: "Partly done.", at: 77 });
  });

  it("reads as plain sentences: no code, headings, list marks, emphasis, link targets or filler", () => {
    const text = [
      "Done!",
      "",
      "## Summary",
      "Here's what I changed:",
      "- Added a **dark mode** switch to `Settings`",
      "- It remembers the [choice](https://example.com)",
      "```ts",
      "const x = 1;",
      "```",
      "1. The tests pass.",
      "Also cleaned up. And more. And even more.",
    ].join("\n");
    expect(plainSummary(text)).toBe("Added a dark mode switch to Settings. It remembers the choice. The tests pass. Also cleaned up.");
  });

  it("is cut when one sentence runs long", () => {
    const long = plainSummary(`${"word ".repeat(200)}.`);
    expect(long.length).toBe(480);
    expect(long.endsWith("…")).toBe(true);
  });
});

describe("the preview", () => {
  it("is the last address a server command printed, as the desktop finds it", () => {
    const events = turn(
      bash("npm run dev", "ready - started server on 0.0.0.0:3000, url: http://0.0.0.0:3000"),
      bash("pnpm dev --port 4000", "  VITE v5  ready\n  ➜  Local:   http://127.0.0.1:4000/app?x=1\n  ➜  Network: use --host"),
    );
    expect(output(events).preview).toEqual({ url: "http://localhost:4000/app?x=1", port: 4000, label: "localhost:4000/app?x=1" });
  });

  it("says the same when the history is read again, and follows a call whose output changed", () => {
    const input = { command: "./serve.sh" };
    const first = { events: turn(call("Bash", input, "Server listening on http://localhost:8080")), images: [] };
    expect(sessionOutput(first).preview).toMatchObject({ port: 8080 });
    expect(sessionOutput({ events: [...first.events, answer("Still going")], images: [] }).preview).toMatchObject({ port: 8080 });
    expect(sessionOutput({ events: turn(call("Bash", input, "Server listening on http://localhost:9090")), images: [] }).preview).toMatchObject({ port: 9090 });
    expect(sessionOutput({ events: turn(call("Bash", input, "nothing here")), images: [] }).preview).toBeNull();
  });

  it("comes from any command whose output says a server is ready", () => {
    expect(output(turn(bash("./serve.sh", "Server listening on http://localhost:8080")))).toMatchObject({ preview: { port: 8080 } });
    expect(output(turn(call("BashOutput", { bash_id: "b1" }, "Local: http://localhost:5173/")))).toMatchObject({ preview: { port: 5173 } });
  });

  it("is not a file read, a request, or a failed command", () => {
    expect(output(turn(bash("cat vite.config.ts", "Local: http://localhost:5173")))).toMatchObject({ preview: null });
    expect(output(turn(bash("curl http://localhost:3000/api", "ok from http://localhost:3000")))).toMatchObject({ preview: null });
    expect(output(turn(bash("npm run dev", "Error: port in use http://localhost:3000", { isError: true })))).toMatchObject({ preview: null });
    expect(output(turn(call("Read", { file_path: "README.md" }, "Local: http://localhost:3000")))).toMatchObject({ preview: null });
  });

  it("comes from the agent's own words only when they say it is running", () => {
    expect(serverIn("The app is running at http://localhost:3000.")).toEqual({ url: "http://localhost:3000", port: 3000, label: "localhost:3000" });
    expect(serverIn("I changed http://localhost:3000/api's handler.")).toBeNull();
    expect(output(turn([answer("It's now available at http://localhost:8000/docs")]))).toMatchObject({ preview: { url: "http://localhost:8000/docs" } });
  });

  it("opens through a forwarded port's link with the page the agent opened", () => {
    const preview = { url: "http://localhost:5173/settings?tab=2#top", port: 5173, label: "" };
    expect(forwardedUrl("https://p-5173.cm1.nexus.run", preview)).toBe("https://p-5173.cm1.nexus.run/settings?tab=2#top");
    expect(forwardedUrl("https://p.nexus.run/?token=t", preview)).toBe("https://p.nexus.run/settings?token=t&tab=2#top");
    expect(forwardedUrl("https://p.nexus.run/?token=t", { ...preview, url: "http://localhost:5173/" })).toBe("https://p.nexus.run/?token=t");
  });
});

describe("screenshots", () => {
  it("are images from screenshot, browser and computer-use tools and saved artifacts, newest first", () => {
    const events = turn(
      call("mcp__nexus_browser__browser_screenshot", { description: "Settings with dark mode on" }, "", { images: ["a"] }),
      call("computer", { action: "screenshot" }, "", { images: ["b"] }),
      call("Read", { file_path: "/repo/.nexus/artifacts/home_page-dark.png" }, "", { images: ["c"] }),
      call("Read", { file_path: "/repo/public/logo.png" }, "", { images: ["d"] }),
    );
    const out = output(events, [image("a"), image("b", "b", "Desktop"), image("c"), image("d")]);
    expect(out.screenshots.map(({ id, caption }) => [id, caption])).toEqual([
      ["c", "home page dark"],
      ["b", "Desktop"],
      ["a", "Settings with dark mode on"],
    ]);
  });

  it("leave out failed calls, missing images and repeats", () => {
    const events = turn(
      call("browser_screenshot", {}, "", { images: ["a"], isError: true }),
      call("browser_screenshot", {}, "", { images: ["missing", "b"] }),
      call("browser_screenshot", {}, "", { images: ["c"] }),
    );
    const out = output(events, [image("a"), image("b", "same"), image("c", "same")]);
    expect(out.screenshots.map(({ id, caption }) => [id, caption])).toEqual([["b", "Screenshot"]]);
  });

  it("keep the newest few", () => {
    const ids = Array.from({ length: MAX_SCREENSHOTS + 5 }, (_, i) => `s${i}`);
    const out = output(turn(...ids.map((id) => call("browser_screenshot", {}, "", { images: [id] }))), ids.map((id) => image(id)));
    expect(out.screenshots).toHaveLength(MAX_SCREENSHOTS);
    expect(out.screenshots[0]!.id).toBe(ids.at(-1));
  });
});

describe("what was too large", () => {
  // A cloud machine's history as Gateway gives it: each event's JSON text, or none when it was over the cap.
  const history = [
    { kind: "tool", id: "s1", name: "mcp__nexus_browser__browser_screenshot", input: {} },
    { kind: "toolResult", id: "s1", output: "", isError: false, truncated: false, images: [{ mediaType: "image/jpeg", data: "kept", name: null }], imagesOmitted: 1 },
    { kind: "tool", id: "s2", name: "computer", input: { action: "screenshot" } },
    { kind: "toolResult", id: "s2", output: "", isError: false, truncated: false, imagesOmitted: 2 },
    { kind: "tool", id: "r1", name: "Read", input: { file_path: "/repo/public/logo.png" } },
    { kind: "toolResult", id: "r1", output: "", isError: false, truncated: false, imagesOmitted: 1 },
  ].map((event, index) => ({ seq: index + 1, at: index, body: JSON.stringify(event) }));
  const read = (events: { seq: number; at: number; body: string | null }[]) => {
    const converted = cloudEventsToOpened(events);
    return sessionOutput(syncedTimeline(converted.opened), leftOut(converted));
  };

  it("counts the screenshots a cloud machine left out, and the events it sent without a body", () => {
    const out = read([...history, { seq: 7, at: 7, body: null }]);
    expect(out.tooLarge).toEqual({ screenshots: 3, events: 1 });
    expect(out.screenshots.map(({ uri }) => uri)).toEqual(["data:image/jpeg;base64,kept"]);
    expect(tooLargeWords(out.tooLarge)).toBe("3 screenshots and 1 event were too large to show");
  });

  it("gives the Summary something to show when every screenshot was left out", () => {
    const out = read(history.slice(2, 4));
    expect(out.screenshots).toEqual([]);
    expect(hasOutput(out)).toBe(true);
    expect(hasOutput(read([{ seq: 1, at: 1, body: null }]))).toBe(false);
  });

  it("is said in one plain line, or not at all", () => {
    expect(tooLargeWords({ screenshots: 1, events: 0 })).toBe("1 screenshot was too large to show");
    expect(tooLargeWords({ screenshots: 2, events: 0 })).toBe("2 screenshots were too large to show");
    expect(tooLargeWords({ screenshots: 0, events: 3 })).toBe("3 events were too large to show");
    expect(tooLargeWords({ screenshots: 0, events: 0 })).toBeNull();
  });
});

describe("earlier history", () => {
  it("is read while the loaded events lack the pull request or the last edit", () => {
    const edit = turn(call("Edit", { file_path: "a.ts" }, "ok"), [answer("Changed a.")]);
    const pr = bash("gh pr create -t x", "https://github.com/acme/web/pull/1\n");
    expect(needsEarlier(output([...edit, end(), ...turn(pr)]))).toBe(false);
    expect(needsEarlier(output([...edit, end()]))).toBe(true);
    expect(needsEarlier(output(turn(pr)))).toBe(true);
  });
});

describe("the pull request", () => {
  const PR = "https://github.com/acme/web/pull/412";

  it("is the one `gh pr create` printed alone on its line, draft when asked", () => {
    const out = output(turn(bash("gh pr create --draft -t 'Dark mode' --body x", `Creating pull request for dark into main\n\n${PR}\n`)));
    expect(out.pr).toMatchObject({ url: PR, title: "Dark mode", state: "draft", number: 412, repo: "acme/web" });
  });

  it("is not linked from a script that also lists others, or a failed create", () => {
    expect(output(turn(bash("gh pr create -t x && gh pr list", `${PR}\n`))).pr).toBeNull();
    expect(output(turn(bash("gh pr create -t x", `${PR}\n`, { isError: true }))).pr).toBeNull();
    expect(output(turn(bash("gh pr create -t x", `a pull request for branch "dark" into branch "main" already exists:\n${PR}`, { isError: true }))).pr).toMatchObject({ url: PR, state: null });
  });

  it("follows what the agent read and did: view, checks, ready and merge", () => {
    const view = JSON.stringify({ url: PR, number: 412, title: "Dark mode", state: "OPEN", isDraft: true, statusCheckRollup: [
      { __typename: "CheckRun", status: "COMPLETED", conclusion: "SUCCESS" },
      { __typename: "CheckRun", status: "IN_PROGRESS", conclusion: "" },
    ] });
    let events = turn(bash(`gh pr view ${PR} --json url,number,title,state,isDraft,statusCheckRollup`, view));
    expect(output(events).pr).toMatchObject({ title: "Dark mode", state: "draft", checks: { state: "running" } });
    events = [...events, ...bash("gh pr checks 412", "build\tfail\t1m\thttps://x\nlint\tpass\t10s\thttps://y\ntest\tfail\t2m\thttps://z", { isError: true })];
    expect(output(events).pr?.checks).toEqual({ state: "failing", failed: 2 });
    events = [...events, ...bash("gh pr ready", "✓ Pull request acme/web#412 is marked as ready for review")];
    expect(output(events).pr?.state).toBe("open");
    events = [...events, ...bash("gh pr merge --auto --squash", "✓ auto-merge enabled")];
    expect(output(events).pr?.state).toBe("open");
    events = [...events, ...bash("gh pr merge 412 --squash", "✓ Squashed and merged pull request acme/web#412")];
    expect(output(events).pr).toMatchObject({ state: "merged", title: "Dark mode", checks: { state: "failing", failed: 2 } });
  });

  it("reads `gh pr view` as it prints to a pipe", () => {
    const text = `title:\tDark mode\nstate:\tMERGED\nauthor:\tmaya\nnumber:\t412\nurl:\t${PR}\n--\nbody`;
    expect(output(turn(bash("gh pr view", text))).pr).toMatchObject({ title: "Dark mode", state: "merged" });
  });

  it("reads GitHub tools' JSON, and is the latest one touched", () => {
    const rest = JSON.stringify({ html_url: "https://github.com/acme/api/pull/7", number: 7, title: "Fix auth", state: "closed", merged_at: null, draft: false });
    const events = turn(bash("gh pr create -t First", `${PR}\n`), call("mcp__github__create_pull_request", { title: "Fix auth" }, rest));
    expect(output(events).pr).toMatchObject({ url: "https://github.com/acme/api/pull/7", title: "Fix auth", state: "closed" });
    const merged = JSON.stringify({ data: { html_url: "https://github.com/acme/api/pull/7", state: "closed", merged: true } });
    expect(output([...events, ...call("mcp__nexus__writeConnector", {}, merged)]).pr?.state).toBe("merged");
  });

  it("is named in the agent's answer, with no state, but never from a page it read", () => {
    expect(output(turn([answer(`Opened ${PR} for review.`)])).pr).toMatchObject({ url: PR, state: null, title: null });
    expect(output(turn(call("WebFetch", { url: PR }, JSON.stringify({ html_url: PR, state: "open" })))).pr).toBeNull();
    expect(output(turn(call("Read", { file_path: "CHANGELOG.md" }, `See ${PR}`))).pr).toBeNull();
  });
});

describe("when the Summary shows", () => {
  it("shows for a finished session, and for a running one whose turn ended", () => {
    expect(outputShown(false, [])).toBe(true);
    expect(outputShown(true, [{ kind: "turnStart" }, end()])).toBe(true);
  });

  it("hides while the agent works or before it started", () => {
    expect(outputShown(true, [{ kind: "turnStart" }])).toBe(false);
    expect(outputShown(true, [{ kind: "turnStart" }, end(), { kind: "user", text: "more" }])).toBe(false);
    expect(outputShown(true, [])).toBe(false);
  });
});

describe("the screen's two halves", () => {
  it("open on Summary when it shows, keep the person's pick, and are one transcript otherwise", () => {
    expect(sessionTab(true, null)).toBe("summary");
    expect(sessionTab(true, "transcript")).toBe("transcript");
    expect(sessionTab(false, "summary")).toBeNull();
    expect(sessionTab(false, null)).toBeNull();
  });
});

describe("words", () => {
  it("say the checks, the missing pull request and when it was updated", () => {
    expect(checksWords({ state: "passing" })).toBe("checks passing");
    expect(checksWords({ state: "failing", failed: 1 })).toBe("1 check failing");
    expect(checksWords({ state: "failing", failed: 3 })).toBe("3 checks failing");
    expect(checksWords({ state: "running" })).toBe("checks running");
    expect(noPullWords(1)).toBe("1 file changed · no pull request yet");
    expect(noPullWords(4)).toBe("4 files changed · no pull request yet");
    const now = Date.UTC(2026, 10, 30, 12);
    expect(updatedWords(now - 10_000, now)).toBe("Updated just now");
    expect(updatedWords(now - 3 * 60_000, now)).toBe("Updated 3 minutes ago");
  });
});
