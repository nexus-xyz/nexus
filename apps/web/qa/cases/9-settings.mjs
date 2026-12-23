// The model, the reasoning and the permissions of a cloud Code session, new and open.
import { PHONE } from "../browser.mjs";
import { ENDED, FIRST, PROJECTS, SECOND, codeSession } from "../code-session.mjs";
import { open as openNew, pick as pickProject, starts } from "./8-start.mjs";

const OPUS = { id: "anthropic/claude-opus-5-5", name: "Claude Opus 5.5", default: true };
const HAIKU = { id: "anthropic/claude-haiku-5-5", name: "Claude Haiku 5.5" };
const GPT = { id: "openai/gpt-6.1", name: "GPT-6.1", default: true };
const AGENTS = [
  { agent: "claude", name: "Claude Code", models: [OPUS, { id: "anthropic/claude-sonnet-5-5", name: "Claude Sonnet 5.5" }, HAIKU] },
  { agent: "codex", name: "Codex", models: [GPT, { id: "openai/gpt-6.1-mini", name: "GPT-6.1 mini" }] },
  { agent: "opencode", name: "OpenCode", models: [{ id: "xai/grok-5", name: "Grok 5", default: true }] },
];
const START = {
  projects: Object.fromEntries(PROJECTS.map(({ id }) => [id, {}])),
  person: { agent: "claude", mode: "auto" },
  choices: {
    where: [{ kind: "cloud" }],
    agent: AGENTS.map(({ agent }) => agent),
    model: Object.fromEntries(AGENTS.map(({ agent, models }) => [agent, models.map(({ id }) => id)])),
    effort: ["low", "medium", "high", "xhigh", "max"],
    mode: ["default", "acceptEdits", "plan", "auto", "bypassPermissions"],
  },
};
const settings = ({ agent, model, effort, mode }) => JSON.stringify({ agent, model, effort, mode });
const changes = (t) => t.gateway.core.calls.filter(({ call }) => call === "configureSession").map(({ args }) => settings(args));

function serve(t) { t.gateway.agents = AGENTS; t.gateway.start = START; }

async function openCode(t, options) {
  serve(t);
  t.gateway.projects = PROJECTS;
  t.gateway.chats.push(codeSession([...FIRST, ...SECOND, ENDED], { model: "claude-opus-5-5", effort: "high", mode: "auto" }));
  const app = await t.open("/acme/sessions/cs_code", options);
  await app.until((text) => text.title === "Keep people signed in" && text.messages.length > 0);
  await app.wait(600); await app.quiet();
  return app;
}

/** Presses keys, one after the other. */
async function keys(app, ...names) {
  for (const name of names) { await app.page.keyboard.press(name); await app.wait(80); }
  await app.quiet();
}
const tabs = (n) => Array(n).fill("Tab");

// In a new session the project and the machine come before the model.
const openNewMenu = (app) => keys(app, "Tab", "Tab", "Tab", "Enter");
// In the menu, Tab goes from the search to the reasoning (Default, then five levels), then to the five modes.
const HIGH = 4;
const PLAN = 6 + 3;

const picks = Object.fromEntries(["light", "dark"].map((scheme) => [scheme, async (t) => {
  serve(t);
  const app = await openNew(t, { context: { colorScheme: scheme } });
  await pickProject(t, app, 1); await t.shot("chip");
  await openNewMenu(app); await t.shot("menu");
  await app.page.keyboard.type("codex gpt-6.1"); await app.quiet(); await t.shot("searched");
  await keys(app, "Enter"); await app.wait(400); await app.quiet();
  await openNewMenu(app); await keys(app, ...tabs(HIGH), "Enter"); await t.shot("effort");
  await keys(app, ...tabs(PLAN - HIGH), "Enter"); await t.shot("mode");
  await keys(app, "Escape"); await t.shot("picked");
  await app.page.keyboard.type("Fix the sign-in page"); await keys(app, "Enter");
  await app.until((text) => text.messages.length >= 1, 15_000);
  const [started] = await starts(t, app);
  t.check(settings(started ?? {}) === settings({ agent: "codex", model: GPT.id, effort: "high", mode: "plan" }), `the session starts with the picks, got ${settings(started ?? {})}`);
  t.check(changes(t).length === 0, "and needs no second call");
  await app.wait(800); await app.quiet(); await t.shot("started");
}]));

export default {
  "pick what a new Code session runs with, light": picks.light,
  "pick what a new Code session runs with, dark": picks.dark,

  async "a reload keeps the picks of a new Code session"(t) {
    serve(t);
    const app = await openNew(t);
    await pickProject(t, app, 1);
    await openNewMenu(app); await app.page.keyboard.type("haiku"); await keys(app, "Enter"); await app.wait(300);
    await openNewMenu(app); await keys(app, ...tabs(PLAN), "Enter"); await keys(app, "Escape"); await t.shot("picked");
    await app.page.reload(); await app.ready(); await app.quiet(); await t.shot("reloaded");
    await app.focusComposer(); await app.page.keyboard.type("Fix the sign-in page"); await keys(app, "Enter");
    const [started] = await starts(t, app);
    t.check(started?.model === HAIKU.id && started.mode === "plan", `the session starts with the picks, got ${settings(started ?? {})}`);
  },

  async "change an open Code session"(t) {
    const app = await openCode(t);
    await t.shot("chip");
    await app.focusComposer(); await keys(app, "Tab", "Enter"); await t.shot("menu");
    await keys(app, ...tabs(PLAN), "Enter"); await app.wait(300); await app.quiet(); await t.shot("mode");
    await keys(app, "Escape", "Tab", "Enter");
    await app.page.keyboard.type("haiku"); await keys(app, "Enter"); await app.wait(300); await app.quiet(); await t.shot("model");
    t.check(changes(t).join() === [settings({ mode: "plan" }), settings({ agent: undefined, model: HAIKU.id })].join(), `one call for each pick, got ${changes(t)}`);
    await app.page.keyboard.type("Go on"); await keys(app, "Enter");
    await app.until((text) => text.messages.some(({ text }) => text === "Go on"), 15_000);
  },

  async "a change of a Code session that Gateway refuses"(t) {
    const app = await openCode(t);
    t.gateway.core.fail("configureSession", 503, { times: 1 });
    await app.focusComposer(); await keys(app, "Tab", "Enter");
    await app.page.keyboard.type("gpt-6.1 mini"); await keys(app, "Enter");
    const { alert } = await app.until((text) => text.alert !== "", 15_000); await app.quiet(); await t.shot("refused");
    t.check(alert.startsWith("made to fail"), `Gateway's reason, got ${alert}`);
  },

  async "the settings of a Code session on a phone"(t) {
    const app = await openCode(t, { context: PHONE });
    await t.shot("chip");
    await app.page.touchscreen.tap(app.modelChip.x, app.modelChip.y); await app.wait(300); await app.quiet(); await t.shot("menu");
  },
};
