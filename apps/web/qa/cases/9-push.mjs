// Push notifications on this browser: the switch in Settings, with the page's real worker. Playwright's browsers have no
// push service, so the subscription itself is a stand-in, kept over a reload as a browser keeps it.
const SETTINGS = "/acme/settings/preferences";
const KEY = "BHkfDwoWgH0Yjfn-Zc0m2v0vTb7mE3b8dGm8cUqWkE5sR2tL9xYpQaZ1nJ4hC6uV3iO7eK0lMfXwSgTzBrNyDqA";
const NEEDS = { firefox: "asks for no permission in Playwright", webkit: "has no push in Playwright" };

/** The browser's part that Playwright has not. */
function standIn() {
  const kept = "qa.push";
  const made = (key) => {
    const endpoint = `https://push.example/${key.length}`;
    return Object.assign(Object.create(PushSubscription.prototype, {
      endpoint: { value: endpoint },
      options: { value: { applicationServerKey: new Uint8Array(key).buffer, userVisibleOnly: true } },
      toJSON: { value: () => ({ endpoint, keys: { p256dh: "p", auth: "a" } }) },
      unsubscribe: { value: async () => { localStorage.removeItem(kept); return true; } },
    }));
  };
  PushManager.prototype.subscribe = async function ({ applicationServerKey, userVisibleOnly }) {
    if (!userVisibleOnly) throw new Error("a silent push");
    const registration = await navigator.serviceWorker.getRegistration("/app");
    if (!registration?.active) throw new Error("no active Service Worker");
    const key = [...new Uint8Array(applicationServerKey.buffer ?? applicationServerKey)];
    localStorage.setItem(kept, JSON.stringify(key));
    return made(key);
  };
  PushManager.prototype.getSubscription = async () => { const key = localStorage.getItem(kept); return key && made(JSON.parse(key)); };
}

async function open(t, options = {}) {
  const app = await t.open("/acme/sessions/cs_1", options);
  await app.page.context().addInitScript(standIn);
  await app.page.goto(new URL(SETTINGS, app.page.url()).href);
  await app.ready();
  await app.until((now) => now.title === "Settings");
  await app.quiet();
  return app;
}

/** The switch, after Reduce motion and the three ways to show replies. */
async function flip(app) {
  for (let i = 0; i < 5; i += 1) await app.page.keyboard.press("Tab");
  await app.page.keyboard.press("Enter");
}

async function until(t, what, holds) {
  const end = Date.now() + 8_000;
  while (!holds() && Date.now() < end) await new Promise((done) => setTimeout(done, 50));
  t.check(holds(), what);
}

export default {
  "on, over a reload, and off at sign-out": { skip: NEEDS, async run(t) {
    t.gateway.pushKey = KEY;
    const app = await open(t);
    await app.page.context().grantPermissions(["notifications"]);
    await flip(app);
    await until(t, "Gateway has the device", () => t.gateway.devices.length === 1);
    await app.quiet(); await t.shot("on");
    const kept = await app.page.evaluate(() => JSON.parse(localStorage.getItem("nexus.webPush.device")));
    t.check(kept?.id === t.gateway.devices[0].id, `the page keeps the device as nexus.inc's app does, got ${JSON.stringify(kept)}`);
    t.check(JSON.parse(t.gateway.devices[0].token).keys.auth === "a", "Gateway gets the whole subscription");

    const before = t.gateway.log.length;
    await app.page.reload(); await app.ready(); await app.quiet();
    const again = () => t.gateway.log.slice(before).filter((one) => one.path === "/v1/notifications/devices");
    await until(t, "a page load registers it again", () => again().length === 1);
    t.check(t.gateway.devices.length === 1, "it is the same device");
    await t.shot("after a reload");

    // Sign out, in the person's menu.
    await app.page.keyboard.press("Escape"); await app.until((now) => now.title !== "Settings"); await app.quiet();
    await app.click(120, 774); await app.wait(500); await app.click(90, 734);
    await app.page.waitForURL(/sign-out/, { timeout: 8_000 }).catch(() => {});
    t.check(/sign-out/.test(app.url), `the sign-out goes on, got ${app.url}`);
    t.check(t.gateway.devices.length === 0, "Gateway has the device no more");
    const left = await app.page.evaluate(() => [localStorage.getItem("qa.push"), localStorage.getItem("nexus.webPush.device")]);
    t.check(left.every((one) => one === null), `the next person starts with none of it, got ${left}`);
  } },

  "off again": { skip: NEEDS, async run(t) {
    t.gateway.pushKey = KEY;
    const app = await open(t);
    await app.page.context().grantPermissions(["notifications"]);
    await flip(app);
    await until(t, "Gateway has the device", () => t.gateway.devices.length === 1);
    await app.quiet();
    await app.page.keyboard.press("Enter");
    await until(t, "Gateway has it no more", () => t.gateway.devices.length === 0);
    await app.quiet(); await t.shot("off");
    t.check((await app.page.evaluate(() => localStorage.getItem("qa.push"))) === null, "the browser has no subscription");
  } },

  "a Gateway without push": async (t) => {
    const app = await open(t);
    await t.shot("not set up");
    t.check(t.gateway.devices.length === 0, "no device");
  },
};
