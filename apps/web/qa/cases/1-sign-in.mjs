// Who is signed in, and what a refusal looks like.
const settled = (app) => app.quiet(400);

/** nexus.inc says that the person is signed out, once Gateway takes the token no more. */
async function signedOutElsewhere(t, how) {
  const app = await t.open("/acme/sessions/cs_1");
  await app.type("do not lose this");
  t.gateway[how].add("token-1");
  t.gateway.session = { status: 401, body: {}, delayMs: 0 };
  await app.page.keyboard.press("Enter");
  await app.page.waitForURL(/sign-in/, { timeout: 5000 }).catch(() => {});
  t.check(app.url === "/app/sign-in", `goes to nexus.inc's sign-in page, got ${app.url}`);
  const back = new URL(app.page.url()).searchParams.get("redirect_url") ?? "";
  t.check(back.endsWith("/acme/sessions/cs_1"), `which comes back to the chat, got "${back}"`);
  t.gateway.session = { status: 200, delayMs: 0 };
  await app.page.goto(new URL("/acme/sessions/cs_1", app.page.url()).href); await app.ready();
  const text = await app.text(); await t.shot("again");
  const kept = (await app.draft()) === "do not lose this" || text.messages.some((one) => one.text === "do not lose this");
  t.check(kept, "the unsent text survives signing in again");
}

export default {
  async "signed in"(t) {
    t.gateway.notices = [];
    const app = await t.open("/acme");
    const text = await app.until((now) => now.chats.length === 5);
    t.check(text.chats[0] === "Inbox" && text.chats.length === 5, `the Inbox and 4 chats listed, got ${text.chats}`);
    t.check(app.url === "/acme", `address /acme, got ${app.url}`);
    t.check((await app.page.title()).includes("Nexus"), `title ${await app.page.title()}`);
    const errors = app.console.filter((line) => !line.startsWith("warning"));
    t.check(errors.length === 0, `no console errors, got ${errors[0]}`);
    await t.shot("home");
  },

  async "signed out"(t) {
    t.gateway.session = { status: 401, body: { error: { message: "no session" } }, delayMs: 0 };
    const app = await t.open("/acme/sessions/cs_1", { ready: false });
    await app.drawn(); await settled(app);
    await t.shot("signed-out");
    t.check(t.gateway.core.calls.length === 0, "no chat is asked for without a sign-in");
  },

  async "not a member"(t) {
    t.gateway.session = { status: 403, body: { error: { message: "no", code: "not_a_member" } }, delayMs: 0 };
    const app = await t.open("/beta", { ready: false });
    await app.drawn();
    const text = await app.until((text) => /access/.test(text.title), 15_000);
    t.check(/don't have access to beta/.test(text?.title), `says no access, got "${text?.title}"`);
    await settled(app); await t.shot("no-access");
  },

  async "invitation needed"(t) {
    t.gateway.session = { status: 403, body: { error: { message: "no", code: "invite_required" } }, delayMs: 0 };
    const app = await t.open("/acme", { ready: false });
    await app.page.waitForURL(/invite/, { timeout: 30_000 }).catch(() => {});
    t.check(/invite/.test(app.url), `goes to the invitation page, got ${app.url}`);
  },

  async "session route down"(t) {
    t.gateway.session = { status: 502, body: { error: { message: "Gateway is down" } }, delayMs: 0 };
    const app = await t.open("/acme/sessions/cs_1", { ready: false });
    await app.drawn(); await settled(app);
    const text = await app.text();
    await t.shot("down");
    t.note({ alert: text?.alert });
    t.gateway.session = { status: 200, delayMs: 0 };
    const again = await app.until((text) => text.chats.length > 0, 15_000);
    t.check(again?.chats.length > 0, "comes back by itself once the server answers; a signed-in person sees a Sign in page");
  },

  async "offline at start"(t) {
    t.gateway.fail("POST", /api\/session/, 0, { times: 0 });
    const ctx = await t.context();
    await ctx.route("**/app/api/session", (route) => route.abort("internetdisconnected"));
    const app = await t.open("/acme", { ctx, ready: false });
    await app.drawn(); await settled(app);
    await t.shot("offline-start");
    await ctx.unroute("**/app/api/session");
    const text = await app.until((text) => text.chats.length > 0, 15_000);
    t.check(text?.chats.length > 0, "opens by itself once the network is back; a signed-in person sees a Sign in page");
  },

  async "slow sign-in"(t) {
    t.gateway.session.delayMs = 4000;
    const app = await t.open("/acme", { ready: false });
    await app.drawn(); await app.wait(500);
    await t.shot("waiting");
    const text = await app.until((text) => text.chats.length > 0, 10_000);
    t.check(text?.chats.length === 4, "opens after a slow answer");
  },

  async "token expires in an open tab"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.type("half a thought");
    t.gateway.expired.add("token-1");
    await app.openChat("cs_2");
    const text = await app.until((text) => text.messages.length > 0 && /Wasm/.test(text.title), 4000);
    t.check(text?.messages.length === 12, "asks nexus.inc for a new token and opens the chat; the person is still signed in");
    await t.shot("expired");
  },

  async "a sign-in withdrawn on another device"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    t.gateway.withdrawn.add("token-1");
    await app.openChat("cs_2");
    const text = await app.until((text) => text.messages.length > 0 && /Wasm/.test(text.title), 4000); await t.shot("withdrawn");
    t.check(text?.messages.length === 12, "asks nexus.inc for a new token at once and opens the chat");
    t.check(text?.alert === "", `nothing is said, got "${text?.alert}"`);
  },

  // Gateway closes the connection of a sign-in that ended, at any moment. Here it happens as Enter is pressed.
  "sign-in ends while a message is sent": (t) => signedOutElsewhere(t, "expired"),

  "signed out on another device": (t) => signedOutElsewhere(t, "withdrawn"),

  async "sign out"(t) {
    const app = await t.open("/acme");
    await app.click(120, 800 - 26);
    await app.wait(500);
    await t.shot("menu");
    await app.click(90, 800 - 66);
    await app.page.waitForURL(/sign-out/, { timeout: 5000 }).catch(() => {});
    t.check(/sign-out/.test(app.url), `goes to the sign-out page, got ${app.url}`);
  },
};
