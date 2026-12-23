// Starting a cloud Code session: the project under the composer, "+" on a project, and what goes to Gateway.
import { PROJECTS } from "../code-session.mjs";

const START = {
  projects: Object.fromEntries(PROJECTS.map(({ id }) => [id, {}])),
  person: { agent: "claude" },
  choices: { where: [{ kind: "cloud" }], agent: ["claude"] },
};
const NOT_IN_CODE = "Code sessions can't take images or files in the browser yet.";
const calls = (t, name) => t.gateway.core.calls.filter(({ call }) => call === name).map(({ args }) => args);

/** The starts Gateway got, once there are `n`: a message shows before its call goes out. */
export async function starts(t, app, n = 1) {
  for (let i = 0; i < 100 && calls(t, "createSession").length < n; i += 1) await app.wait(100);
  return calls(t, "createSession");
}

export async function open(t, options) {
  t.gateway.projects = PROJECTS;
  t.gateway.start ??= START;
  const app = await t.open("/acme", options);
  await app.until((text) => text.title === "New session"); await app.quiet();
  return app;
}

/** The middle of the project chip: the first chip under the composer, which is in the middle of an empty chat. */
async function chip(app) {
  const { width, height } = app.page.viewportSize();
  const narrow = width < 640;
  const left = narrow ? 16 : 256 + (width - 256 - Math.min(width - 256 - 64, 720)) / 2;
  // The last line of text over the window's foot is the chips' one.
  const lines = await app.lines({ x: left + 8, y: height / 2 + 60, width: 100, height: 140, ink: 60 });
  const [top, bottom] = lines.at(-1);
  return [left + 40, (top + bottom) / 2];
}

/** Opens the project menu and presses its row `at`: 0 is "No project", then the projects. */
export async function pick(t, app, at, name) {
  const [x, y] = await chip(app);
  await app.click(x, y); await app.wait(400); await app.quiet();
  if (name) await t.shot(name);
  const row = 31;
  // Under the chip: its half, the gap, the box's inset; the "Projects" title is 22 tall.
  const first = y + 14 + 8 + 5 + row / 2;
  await app.click(x + 40, at === 0 ? first : first + row * at + 23); await app.wait(400); await app.quiet();
}

const works = Object.fromEntries(["light", "dark"].map((scheme) => [scheme, async (t) => {
  const app = await open(t, { context: { colorScheme: scheme } });
  await t.shot("chat");
  await pick(t, app, 1, "menu");
  await t.shot("project");
  // The pick puts the caret back.
  await app.page.keyboard.type("Fix the sign-in page"); await app.wait(200);
  await app.page.keyboard.press("Enter");
  const text = await app.until((text) => text.messages.length >= 2, 15_000);
  const started = await starts(t, app);
  t.check(started.length === 1 && started[0].project === "pr_1" && started[0].text === "Fix the sign-in page" && started[0].where?.kind === "cloud", `one session starts in the project, got ${JSON.stringify(started)}`);
  t.check(calls(t, "sendSessionMessage").length === 0, "the message goes with the start, and not again");
  t.check(text.messages[0].text === "Fix the sign-in page", `the message shows, got ${text.messages[0].text}`);
  t.check(/\/acme\/sessions\/cs_\d+$/.test(app.url), `the session's address, got ${app.url}`);
  t.check(text.chats.includes("Fix the sign-in page"), "it is in the list");
  t.check(text.alert === "", `no error, got ${text.alert}`);
  await app.wait(1_500); await app.quiet(); await t.shot("started");
}]));

export default {
  "start a Code session, light": works.light,
  "start a Code session, dark": works.dark,

  async "start a chat with projects about"(t) {
    const app = await open(t);
    await pick(t, app, 2);
    await pick(t, app, 0);
    await app.page.keyboard.type("Where to eat?"); await app.page.keyboard.press("Enter");
    await app.until((text) => text.messages.length >= 2, 15_000);
    t.check(calls(t, "createSession").length === 0, "no project, no Code session");
    t.check(calls(t, "sendSessionMessage").length === 1, "the chat gets the message");
  },

  async "a reload keeps the project, and a message that did not go out"(t) {
    const app = await open(t);
    await pick(t, app, 1);
    t.gateway.core.fail("createSession", "offline", { times: 99 });
    await app.page.keyboard.type("Fix the sign-in page"); await app.page.keyboard.press("Enter");
    await app.until((text) => text.messages.length === 1);
    await app.page.reload(); await app.ready();
    t.check((await app.draft()) === "Fix the sign-in page", `the message is back in the composer, got "${await app.draft()}"`);
    await t.shot("back");
    t.gateway.core.faults.length = 0;
    // The start that failed is in the list too. Only the next one counts.
    t.gateway.core.calls.length = 0;
    // At once: the page may not know the projects yet.
    await app.page.reload(); await app.drawn(); await app.focusComposer(); await app.page.keyboard.press("Enter");
    const started = await starts(t, app);
    t.check(started.length === 1 && started[0].project === "pr_1", `it starts in the project, got ${JSON.stringify(started)}`);
  },

  async "start a Code session from a project's plus"(t) {
    const app = await open(t);
    const rows = await app.lines({ x: 40, y: 130, width: 120, height: 600 });
    // The empty project is the last row of the sidebar's projects.
    const [top, bottom] = rows.at(-1);
    const y = (top + bottom) / 2;
    await app.page.mouse.move(120, y, { steps: 3 }); await app.wait(500); await t.shot("over");
    await app.click(256 - 8 - 8 - 11, y); await app.wait(400); await app.quiet(); await t.shot("picked");
    await app.page.keyboard.type("Write the guide"); await app.page.keyboard.press("Enter");
    await app.until((text) => text.messages.length >= 1, 15_000);
    const started = await starts(t, app);
    t.check(started.length === 1 && started[0].project === "pr_2", `it starts in that project, got ${JSON.stringify(started)}`);
  },

  async "start a Code session that Gateway refuses"(t) {
    const app = await open(t);
    t.gateway.core.fail("createSession", 503, { times: 1 });
    await pick(t, app, 1);
    await app.page.keyboard.type("Fix the sign-in page"); await app.page.keyboard.press("Enter");
    const { alert } = await app.until((text) => text.alert !== "", 15_000); await app.quiet(); await t.shot("refused");
    t.check(alert.startsWith("made to fail"), `Gateway's reason, got ${alert}`);
    t.check((await app.draft()) === "Fix the sign-in page", "the message is back in the composer");
    await app.page.keyboard.press("Enter");
    await app.until((text) => text.messages.length >= 1, 15_000);
    t.check((await starts(t, app, 2)).length === 2, "and it starts the second time");
  },

  async "start a Code session with an image"(t) {
    const app = await open(t);
    await pick(t, app, 1);
    await app.pasteImage(64, 64);
    const { alert, attached } = await app.until((text) => text.alert !== "", 5_000); await app.quiet(); await t.shot("refused");
    t.check(alert === NOT_IN_CODE && !attached, `the app says why not, got ${alert}`);
  },

  async "start a Code session on a phone"(t) {
    const app = await open(t, { context: { viewport: { width: 390, height: 844 } } });
    // The list fills a narrow window: its New session opens the form.
    await app.click(90, 100); await app.wait(500); await app.quiet();
    await pick(t, app, 1, "menu"); await t.shot("project");
    await app.page.keyboard.type("Fix it"); await app.page.keyboard.press("Enter");
    await app.until((text) => text.messages.length >= 1, 15_000);
    t.check((await starts(t, app)).length === 1, "it starts");
  },
};
