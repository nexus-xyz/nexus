// Cloud Code sessions: reading one, answering its agent, and what goes to Gateway.
import { ENDED, FAILED, FIRST, FOLDER, PERMISSION, PLAN, PROJECTS, QUESTION, SECOND, SECOND_PERMISSION, codeSession } from "../code-session.mjs";

const AT = "/acme/sessions/cs_code";
const running = [...FIRST, ...SECOND];

/** Opens the session with these events, in light or dark. While its agent waits for an answer, its mark turns (`moving`). */
async function open(t, events, { row, scheme = "light", workspace, moving = false } = {}) {
  t.gateway.chats.push({ ...codeSession(events, row), workspace });
  t.gateway.projects = PROJECTS;
  const app = await t.open(AT, { context: { colorScheme: scheme }, moving });
  await app.until((text) => text.title === "Keep people signed in" && text.messages.length > 0);
  await app.quiet();
  return app;
}

const calls = (t, name) => t.gateway.core.calls.filter(({ call }) => call === name).map(({ args }) => args);
const both = (run) => Object.fromEntries(["light", "dark"].map((scheme) => [scheme, (t) => run(t, scheme)]));
const reads = both(async (t, scheme) => {
  const app = await open(t, [...running, ENDED], { scheme });
  await t.shot("end");
  await app.click(700, 400);
  await app.page.keyboard.press("Home"); await app.quiet(); await t.shot("start");
  const { messages, alert } = await app.text();
  const said = messages.map(({ text }) => text).join("\n");
  t.check(messages[0]?.text.startsWith("The sign-in page signs people out"), `the person's words, got ${messages[0]?.text}`);
  t.check(said.includes("npm test") && said.includes("failed"), "the steps are read out, and that one failed");
  t.check(said.includes("The page now renews the token first"), "the answer is read out");
  t.check(alert === "", `no error, got ${alert}`);
});
const permits = both(async (t, scheme) => {
  const app = await open(t, [...running, PERMISSION, SECOND_PERMISSION], { scheme, moving: true });
  await t.shot("asks");
  // Its Allow has the keys, once the moment for an Enter meant for something else has passed.
  await app.wait(800);
  await app.page.keyboard.press("Enter");
  await app.wait(400);
  const [answer] = calls(t, "answerSessionPrompt");
  t.check(answer?.requestId === "rq_1" && answer.decision === "allow", `Enter allows the first one, got ${JSON.stringify(answer)}`);
  await app.quiet(); await t.shot("next");
});
const asks = both(async (t, scheme) => {
  const app = await open(t, [...running, QUESTION], { scheme, moving: true });
  await t.shot("first");
  await app.page.keyboard.press("1"); await app.wait(400); await app.quiet(); await t.shot("second");
  await app.page.keyboard.press("1"); await app.page.keyboard.press("3"); await app.page.keyboard.press("Enter");
  await app.wait(400); await app.quiet(); await t.shot("check");
  await app.page.keyboard.press("Enter"); await app.wait(400);
  const [answer] = calls(t, "answerSessionPrompt");
  const wanted = { "How long should the test wait?": ["Use a fake clock"], "Which browsers should it run in?": ["Chrome", "Safari"] };
  t.check(answer?.decision === "allow" && JSON.stringify(answer.answers) === JSON.stringify(wanted), `each question's answer goes out, got ${JSON.stringify(answer)}`);
  await app.page.keyboard.type("Thanks"); await app.wait(150);
  t.check((await app.draft()) === "Thanks", "the composer is back, with the keys");
});
/** The side pane's Changes: opened from the head, it follows the agent, and closed it follows nothing. */
const changes = both(async (t, scheme) => {
  const app = await open(t, [...running, ENDED], { scheme, workspace: FOLDER });
  const { width } = app.page.viewportSize();
  t.check(calls(t, "watchSessionChanges").length === 0, "closed, the pane asks for nothing");
  const toggle = [width - 8 - 14, 8 + 22];
  await app.click(...toggle); await app.wait(600); await app.quiet(); await t.shot("open");
  const read = calls(t, "getSessionDiff").map(({ path }) => path).sort();
  t.check(JSON.stringify(read) === JSON.stringify(["src/session.test.ts", "src/session.ts"]), `the two changed files are read, got ${JSON.stringify(read)}`);
  t.gateway.core.fake.emit({ session: "cs_code", file: { path: "src/clock.ts", text: "export const clock = fake();\n" } });
  await app.wait(1_500); await app.quiet(); await t.shot("follows");
  t.check(calls(t, "getSessionDiff").some(({ path }) => path === "src/clock.ts"), "a file the agent writes next is read too");
  await app.click(...toggle); await app.wait(300); await app.quiet(); await t.shot("closed");
});

/** Where the pane and the conversation do not fit side by side, the pane takes its place and still closes. */
async function narrow(t) {
  t.gateway.chats.push({ ...codeSession([...running, ENDED]), workspace: FOLDER });
  t.gateway.projects = PROJECTS;
  for (const width of [800, 640, 390]) {
    const app = await t.open(AT, { context: { viewport: { width, height: 800 } } });
    await app.until((text) => text.messages.length > 0); await app.quiet();
    // The button that opens the pane and the one that closes it are at the same place.
    const press = async () => { await app.click(width - 8 - 14, 8 + 22); await app.wait(600); await app.quiet(); };
    const opened = () => calls(t, "watchSessionChanges").length;
    const before = opened();
    await press(); await t.shot(`${width}-open`);
    await press(); await t.shot(`${width}-closed`);
    t.check(opened() === before + 1, `at ${width} the first press opens the pane, got ${opened() - before}`);
    await press();
    t.check(opened() === before + 2, `at ${width} the second closed it, so the third opens it again, got ${opened() - before}`);
  }
}

/** Opens the side pane and presses along its tabs, from the left, until the one that makes `call` shows. */
async function openTab(t, app, call) {
  const { width } = app.page.viewportSize();
  await app.click(width - 8 - 14, 8 + 22); await app.wait(600); await app.quiet();
  for (let x = width - 440 + 20; x < width - 60 && calls(t, call).length === 0; x += 24) {
    await app.click(x, 8 + 22); await app.wait(250);
  }
  t.check(calls(t, call).length === 1, `the tab opens once, got ${calls(t, call).length}`);
  await app.wait(600); await app.quiet();
}

const files = both(async (t, scheme) => {
  const app = await open(t, [...running, ENDED], { scheme, workspace: FOLDER });
  await openTab(t, app, "listSessionFiles");
  await t.shot("tree");
});

/** The Terminal tab: a shell opens and takes the keys, and a paste arrives whole and marked. */
const shell = both(async (t, scheme) => {
  const app = await open(t, [...running, ENDED], { scheme, workspace: FOLDER });
  await openTab(t, app, "listTerminals");
  const [opened] = calls(t, "openTerminal");
  t.check(opened?.cols > 20 && opened.rows > 10, `a shell opens at the pane's size, got ${JSON.stringify(opened)}`);
  const print = (text) => t.gateway.core.fake.emit({ session: "cs_code", print: { terminal: calls(t, "watchTerminal")[0].terminal, text } });
  const written = () => calls(t, "writeTerminal").map(({ data }) => Buffer.from(data, "base64").toString()).join("");
  await app.page.keyboard.type("ls"); await app.page.keyboard.press("Tab"); await app.wait(400);
  t.check(written() === "ls\t", `the shell gets the keys and Tab, got ${JSON.stringify(written())}`);
  print("\x1b[2J\x1b[H\x1b[1;32m~/website\x1b[0m $ npm test\r\n\x1b[31m1 failed\x1b[0m, \x1b[32m12 passed\x1b[0m\r\n\x1b[7m done \x1b[0m 漢字 ┌──┐\r\n\x1b[?2004h$ ");
  await app.wait(400); await app.quiet(); await t.shot("prints");
  await app.paste("one\ntwo"); await app.wait(600);
  t.check(written().endsWith("\x1b[200~one\rtwo\x1b[201~"), `a paste is marked, got ${JSON.stringify(written())}`);
  t.check((await app.draft()) === "", "nothing went to the composer");
});

export default {
  async "paste an image"(t) {
    const app = await open(t, [...running, ENDED]);
    await app.type("Look at "); await app.pasteImage(64, 64, "this");
    const { alert, attached } = await app.until((text) => text.alert !== "", 5000); await app.quiet(); await t.shot("refused");
    t.check(alert === "Code sessions can't take images or files in the browser yet.", `the app says why not, got "${alert}"`);
    t.check((await app.text()).alert === alert, "and it stays when the words come");
    t.check(attached === "" && (await app.draft()) === "Look at this", "the words copied with it stay");
  },

  "files in light": files.light,
  "files in dark": files.dark,
  "a shell in light": shell.light,
  "a shell in dark": shell.dark,
  "changes in light": changes.light,
  "changes in dark": changes.dark,
  "the side pane in a narrow window": { seconds: 120, run: narrow },
  "a session in light": reads.light,
  "a session in dark": reads.dark,
  "a permission in light": permits.light,
  "a permission in dark": permits.dark,
  "a question in light": asks.light,
  "a question in dark": asks.dark,

  async "a plan"(t) {
    const app = await open(t, [...running, PLAN], { moving: true });
    await t.shot("asks");
    t.check(calls(t, "answerSessionPrompt").length === 0, "nothing goes out by itself");
    const { width, height } = app.page.viewportSize();
    // "Implement", the last button of the card at the window's foot.
    const row = height - 28 - 14 - 16;
    const [left] = [256 + (width - 256) / 2 - 370];
    await app.click(left + 180, row); await app.wait(500); await t.shot("answered");
    const [answer] = calls(t, "answerSessionPrompt");
    t.check(answer?.requestId === "rq_4" && answer.decision === "allow", `the plan is taken, got ${JSON.stringify(answer)}`);
    t.check(calls(t, "configureSession")[0]?.mode === "acceptEdits", "the session goes on with edits allowed");
  },

  async "send, queue and stop"(t) {
    t.gateway.stream.words = Array(400).fill("word");
    const app = await open(t, FIRST);
    await app.send("Now write the notes"); await app.wait(700); await t.shot("works");
    await app.page.keyboard.type("Then open a pull request"); await app.page.keyboard.press("Enter");
    await app.wait(500); await t.shot("queued");
    t.check(calls(t, "sendSessionMessage").length === 2, "both messages go out");
    await app.page.keyboard.press("Escape");
    await app.wait(800); await t.shot("stopped");
    t.check(calls(t, "interruptSession").length === 1, "Escape stops the turn, once");
    const { messages } = await app.text();
    t.check(messages.some(({ text }) => text === "Then open a pull request"), "what waited goes on");
  },

  async "a turn that failed says why"(t) {
    const app = await open(t, [...running, FAILED]);
    await t.shot("failed");
    const { messages } = await app.text();
    t.check(messages.some(({ text }) => text.includes("The model is busy")), "the reason is in the transcript");
  },

  async "a machine that starts"(t) {
    await open(t, FIRST, { row: { state: "starting" } });
    await t.shot("starts");
  },

  async "a machine that does not answer"(t) {
    const app = await open(t, FIRST);
    t.gateway.core.fail("sendSessionMessage", "offline", { times: 1 });
    await app.send("Are you there?"); await app.wait(600); await t.shot("does-not-answer");
    t.check((await app.draft()) === "Are you there?", "the message is not lost");
  },

  /** A machine that sleeps gives no list. The pane says so, and shows the list once there is one. */
  async "changes of a machine that does not answer"(t) {
    for (const call of ["watchSessionChanges", "getSessionGit"]) t.gateway.core.fail(call, "offline");
    const app = await open(t, [...running, ENDED], { workspace: FOLDER });
    const { width } = app.page.viewportSize();
    await app.click(width - 8 - 14, 8 + 22);
    // The app asks a few times before it says so.
    const says = () => app.lines({ x: 860, y: 340, width: 400, height: 140 });
    for (let i = 0; i < 40 && (await says()).length === 0; i += 1) await app.wait(500);
    await t.shot("says-so");
    t.check((await says()).length > 0, "the pane says why it is empty");
    t.gateway.core.faults.length = 0;
    for (let i = 0; i < 40 && calls(t, "getSessionDiff").length === 0; i += 1) await app.wait(500);
    await app.quiet(); await t.shot("answers");
    t.check(calls(t, "getSessionDiff").length > 0, "the changes come by themselves once it answers");
  },

  async "the list has the project, and nothing local"(t) {
    t.gateway.chats.push({ ...codeSession(FIRST), id: "cs_child", title: "Check Safari", row: { ...codeSession([]).row, parent: "cs_code" } });
    t.gateway.chats.push({ ...codeSession(FIRST), id: "cs_mine", title: "On my own computer", row: { ...codeSession([]).row, where: { kind: "local", machine: "laptop" } } });
    const app = await open(t, FIRST);
    const { chats } = await app.text();
    t.check(chats.includes("Keep people signed in") && chats.includes("Check Safari"), `the cloud sessions, got ${chats}`);
    t.check(!chats.includes("On my own computer"), "no session of a computer");
    await t.shot("list");
    await app.openChat("cs_1");
    const chat = await app.until((text) => text.title === "Release plan" && text.messages.length === 12);
    t.check(chat.title === "Release plan" && chat.messages.length === 12, "a chat still opens as a chat");
  },
};
