// A cloud Code session for the cases: a turn that ended, with the rows an agent's work has, and a second one.
const call = (id, name, input, output, isError = false) => [
  { kind: "tool", id, name, input, parent: null },
  { kind: "toolResult", id, output, isError, truncated: false },
];
const text = (id, said) => ({ kind: "text", id, text: said, parent: null });
const end = (turnId, durationMs, status = "completed", error = null) => ({ kind: "turnEnd", turnId, status, costUsd: 0.42, durationMs, error });

/** The turn that ended. */
export const FIRST = [
  { kind: "user", text: "The sign-in page signs people out after a minute. Find out why and fix it." },
  { kind: "setup", id: "su_1", command: "npm ci", status: "running", output: "", exitCode: null, durationMs: null },
  { kind: "setup", id: "su_1", command: "npm ci", status: "done", output: "added 214 packages in 9s\n", exitCode: 0, durationMs: 9_000 },
  { kind: "turnStart", turnId: "tu_1" },
  { kind: "thinking", id: "th_1", text: "The token may be read before it is renewed. I should look at where the session starts.", parent: null },
  text("m_1", "I will look at how the page keeps the session first."),
  ...call("t_1", "Grep", { pattern: "renewToken", path: "src" }, "src/session.ts:12\nsrc/page.ts:40"),
  ...call("t_2", "Read", { file_path: "/work/website/src/session.ts" }, "1  export function start() {\n2    const token = read();\n3    renewToken();\n4  }"),
  ...call("t_3", "Bash", { command: "npm test", description: "Run the tests" }, "1 test failed: the session ends after 60 seconds", true),
  text("m_2", "The page reads the token **before** it renews it, so it keeps the old one."),
  ...call("t_4", "Edit", { file_path: "/work/website/src/session.ts", old_string: "  const token = read();\n  renewToken();", new_string: "  renewToken();\n  const token = read();" }, "The file was updated."),
  ...call("t_5", "Bash", { command: "npm test", description: "Run the tests again" }, "12 tests passed"),
  text("m_3", "Fixed. The page now renews the token first, then reads it:\n\n```ts\nrenewToken();\nconst token = read();\n```\n\n- All 12 tests pass.\n- I changed one file, `src/session.ts`."),
  end("tu_1", 83_000),
];

/** The second turn, which runs. */
export const SECOND = [
  { kind: "user", text: "Add a test for it too." },
  { kind: "turnStart", turnId: "tu_2" },
  ...call("t_6", "TodoWrite", { todos: [
    { content: "Read the tests", status: "completed", activeForm: "Reading the tests" },
    { content: "Write the test", status: "in_progress", activeForm: "Writing the test" },
    { content: "Run all tests", status: "pending", activeForm: "Running all tests" },
  ] }, "The list was updated."),
  text("m_4", "I will add a test that waits over a minute."),
];

export const ENDED = end("tu_2", 12_000);
export const FAILED = end("tu_2", 12_000, "error", "The model is busy. Try again in a minute.");

const ask = (requestId, tool, input, description = null) => ({ kind: "approval", requestId, toolUseId: null, tool, input, description, suggestions: [] });
export const PERMISSION = ask("rq_1", "Bash", { command: "npm run test:slow -- --only session", description: "Run the slow test" });
export const SECOND_PERMISSION = ask("rq_2", "Write", { file_path: "/work/website/src/session.test.ts", content: "test(\"stays signed in\", () => {});\n" });
const option = (label, description) => ({ label, description });
export const QUESTION = ask("rq_3", "AskUserQuestion", { questions: [
  { question: "How long should the test wait?", header: "Wait", multiSelect: false, options: [option("Use a fake clock", "Fast, and it never fails by chance"), option("Wait 61 seconds", "Slow, and closest to real use")] },
  { question: "Which browsers should it run in?", header: "Browsers", multiSelect: true, options: [option("Chrome", ""), option("Firefox", ""), option("Safari", "")] },
] });
export const PLAN = ask("rq_4", "ExitPlanMode", { plan: "# Test the session\n\n1. Give the page a fake clock.\n2. Move it on by 61 seconds.\n3. Check that the person is still signed in." });

/** The session as one of the fake Gateway's chats. `row` changes what the list says of it. */
export const codeSession = (events, row = {}) => ({
  id: "cs_code",
  title: "Keep people signed in",
  events,
  row: { kind: "code", project: "pr_1", agent: "claude", ...row },
});

export const PROJECTS = [{ id: "pr_1", name: "website", org: "acme" }, { id: "pr_2", name: "with no session", org: "acme" }];

/** The folder of the session, with what the agent changed since the last commit. */
export const FOLDER = { files: {
  "src/session.ts": { git: "tracked", was: "export function start() {\n  const token = read();\n  renewToken();\n}\n", text: "export function start() {\n  renewToken();\n  const token = read();\n}\n" },
  "src/session.test.ts": { git: "untracked", text: "test(\"stays signed in\", () => {\n  clock.tick(61_000);\n  expect(signedIn()).toBe(true);\n});\n" },
  "README.md": { git: "tracked", text: "# Website\n" },
} };
