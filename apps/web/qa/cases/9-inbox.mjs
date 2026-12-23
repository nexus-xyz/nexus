// The Inbox in the browser: its row and count, its page, marks, what a row opens, and a Gateway that keeps none.
import { PHONE } from "../browser.mjs";

const ROW = [110, 147];
const ago = (hours) => new Date(Date.now() - hours * 3_600_000).toISOString();
const notice = (id, kind, group, subjectText, hours, readAt = null) =>
  ({ id, kind, group, subjectText, subject: { type: "organization", id: "t_acme" }, sources: [], count: 1, readAt, updatedAt: ago(hours) });
const notices = () => [
  notice("n_limit", "usage.hard_stop_reached", "usage_and_billing", "Acme reached its monthly limit", 1),
  notice("n_skill", "requests.skill_promotion_requested", "requests_and_approvals", "Grace Hopper asks to share a skill", 3),
  notice("n_joined", "requests.member_joined", "requests_and_approvals", "Sam Rivera joined Acme", 5),
  notice("n_github", "integrations.connector_disconnected", "automations_and_integrations", "GitHub was disconnected", 26, ago(20)),
];
const LIMIT = "Acme reached its monthly limit";
const has = (text, words) => text.messages.some((one) => one.text.includes(words));

async function open(t, address, options) {
  t.gateway.notices = notices();
  const app = await t.open(address, options);
  await app.quiet();
  return app;
}

const reads = Object.fromEntries(["light", "dark"].map((scheme) => [scheme, async (t) => {
  const app = await open(t, "/acme/sessions/cs_1", { context: { colorScheme: scheme } });
  await app.until((now) => now.chats.includes("Inbox"));
  await app.click(...ROW);
  let text = await app.until((now) => has(now, LIMIT));
  t.check(app.url === "/acme/notifications" && text.title === "Inbox", `the Inbox's own address, got ${text.title} at ${app.url}`);
  t.check(text.messages.length === 4, `every notification, got ${JSON.stringify(text.messages)}`);
  await app.page.mouse.move(760, 60); await app.quiet(); await t.shot("inbox");
  await app.back();
  text = await app.until((now) => now.title === "Release plan");
  t.check(app.url === "/acme/sessions/cs_1", `Back has the chat again, got ${app.url}`);
}]));

export default {
  "read, light": reads.light,
  "read, dark": reads.dark,

  async "an address opens it, and a new notification comes in"(t) {
    const app = await open(t, "/acme/notifications");
    await app.until((now) => has(now, LIMIT));
    t.gateway.notices.unshift(notice("n_new", "integrations.connector_disconnected", "automations_and_integrations", "Linear was disconnected", 0));
    const text = await app.until((now) => has(now, "Linear was disconnected"), 12_000);
    t.check(text.messages.length === 5, `the new one is there without a reload, got ${text.messages.length}`);
  },

  async "a row opens its page"(t) {
    const app = await open(t, "/acme/notifications");
    await app.until((now) => has(now, LIMIT));
    await app.quiet();
    // The first row of the first section.
    await app.click(700, 262);
    await app.page.waitForURL(/\/app\/acme\/spend/, { timeout: 15_000 });
    t.check(t.gateway.marks.join() === "n_limit read", `it is read when its page opens, got ${t.gateway.marks}`);
  },

  async "no inbox for the person"(t) {
    const app = await t.open("/acme");
    await app.quiet();
    t.check(!(await app.text()).chats.includes("Inbox"), "no row that leads nowhere");
  },

  async "on a phone"(t) {
    const app = await open(t, "/acme/notifications", { context: PHONE });
    await app.until((now) => has(now, LIMIT));
    await app.quiet(); await t.shot("phone");
  },
};
