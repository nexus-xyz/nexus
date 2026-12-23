// Settings in the browser: the way in and out, and choices that hold over a reload.
import { PHONE } from "../browser.mjs";

const SETTINGS = "/acme/settings/preferences";
const kept = (app) => app.page.evaluate(() => JSON.parse(localStorage.getItem("nexus.settings") ?? "{}"));
/** The gear at the sidebar's foot, and the page's controls, in a window 1280 by 800. */
const GEAR = [234, 774];

/** Takes the keys from the list's search to the page: a press beside its column, on nothing. */
async function onPage(app) { await app.click(1262, 780); await app.wait(100); }

async function gear(app) { await app.click(...GEAR); await app.wait(300); await app.quiet(); }

const looks = Object.fromEntries(["light", "dark"].map((scheme) => [`the page, ${scheme}`, async (t) => {
  const app = await t.open("/acme/sessions/cs_1", { context: { colorScheme: scheme } });
  await app.quiet(); await t.shot("chat");
  await gear(app);
  t.check(app.url === SETTINGS, `the gear opens Settings, got ${app.url}`);
  t.check((await app.text()).title === "Settings", "a screen reader hears where it is");
  await t.shot("preferences");
}]));

export default {
  ...looks,

  async "back to the chat"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.quiet(); await gear(app);
    await app.page.keyboard.press("Escape");
    let text = await app.until((now) => now.title === "Release plan");
    t.check(app.url === "/acme/sessions/cs_1" && text.title === "Release plan", `Escape goes back, got ${text.title} at ${app.url}`);
    await app.page.goBack(); await app.until((now) => now.title === "Settings");
    t.check(app.url === SETTINGS, `Back opens Settings again, got ${app.url}`);
    await app.page.reload(); await app.ready();
    text = await app.until((now) => now.title === "Settings");
    t.check(text.title === "Settings", "a reload stays in Settings");
    await app.page.evaluate(() => document.querySelector("#nexus-a11y nav[aria-label=Chats] li a").click());
    await app.until((now) => now.title === "Release plan");
    t.check(app.url === "/acme/sessions/cs_1", `a chat's link leaves Settings, got ${app.url}`);
    await app.page.evaluate(() => document.querySelector("#nexus-a11y nav[aria-label=Account] a").click());
    await app.until((now) => now.title === "Settings");
    t.check(app.url === SETTINGS, `a screen reader's link opens Settings in place, got ${app.url}`);
  },

  async "a choice is kept, with the keyboard alone"(t) {
    const app = await t.open(SETTINGS);
    await app.quiet();
    await onPage(app);
    // The three theme cards, Language, Reduce motion, then the three ways to show replies.
    for (let i = 0; i < 5; i += 1) await app.page.keyboard.press("Tab");
    await app.page.keyboard.press("Enter"); await app.wait(200);
    t.check((await kept(app)).reduceMotion === true, `Reduce motion is kept, got ${JSON.stringify(await kept(app))}`);
    await t.shot("saved");
    for (let i = 0; i < 3; i += 1) await app.page.keyboard.press("Tab");
    await app.page.keyboard.press("Enter"); await app.wait(200);
    t.check((await kept(app)).replyStreaming === "word", `Show replies is kept with Desktop's key, got ${JSON.stringify(await kept(app))}`);
    await app.page.reload(); await app.ready(); await app.quiet();
    await t.shot("after a reload");
    t.check((await kept(app)).replyStreaming === "word", "a reload keeps both");
  },

  /** nexus.inc's React pages keep the theme under `nexus.theme`. */
  async "a theme, picked here and on nexus.inc"(t) {
    const app = await t.open(SETTINGS, { context: { colorScheme: "light" } });
    await app.quiet();
    const theme = (page = app.page) => page.evaluate(() => localStorage.getItem("nexus.theme"));
    // A place on the page beside the column, with nothing on it.
    const dark = async () => (await app.pixel(1262, 780))[0] < 100;
    t.check(!(await dark()), "it starts as the system asks");
    // System is picked; the key before it goes round to Dark.
    await onPage(app);
    await app.page.keyboard.press("Tab"); await app.page.keyboard.press("ArrowLeft"); await app.wait(400); await app.quiet();
    t.check(await dark() && (await theme()) === "dark", `the page is dark at once and the choice is kept, got ${await theme()}`);
    await t.shot("dark on a light system");
    await app.page.reload(); await app.drawn(); await app.until((now) => now.title === "Settings"); await app.quiet();
    t.check(await dark(), "a reload keeps it");
    // Another tab of nexus.inc picks light.
    const other = await app.page.context().newPage();
    await other.goto(`${t.gateway.origin}/boot.js`);
    await other.evaluate(() => localStorage.setItem("nexus.theme", "light"));
    await app.wait(500); await app.quiet();
    t.check(!(await dark()), "a pick on nexus.inc's page in another tab holds here at once");
    await other.close();
  },

  async "a language, with the keyboard, and the browser's own"(t) {
    const app = await t.open(SETTINGS);
    await app.quiet(); await t.shot("english"); await onPage(app);
    for (let i = 0; i < 4; i += 1) await app.page.keyboard.press("Tab");
    await app.page.keyboard.press("Enter"); await app.wait(300); await app.quiet(); await t.shot("menu");
    await app.page.keyboard.type("port"); await app.wait(300);
    await app.page.keyboard.press("Enter"); await app.wait(400); await app.quiet(); await t.shot("portuguese");
    t.check((await kept(app)).language === "pt-BR", `the language is kept with Desktop's key, got ${JSON.stringify(await kept(app))}`);
    t.check(app.url === SETTINGS, "Enter picked it and stayed in Settings");
    await app.page.keyboard.press("Escape"); await app.wait(300); await app.quiet(); await t.shot("the workspace in portuguese");
    const spanish = await t.open("/acme/sessions/cs_1", { context: { locale: "es-MX" } });
    await spanish.quiet(); await t.shot("a browser in spanish");
  },

  async "a conversation width, picked here and in another tab"(t) {
    const app = await t.open("/acme/sessions/cs_1", { context: { viewport: { width: 1440, height: 1000 } } });
    await app.quiet(); await t.shot("standard");
    const before = await app.page.screenshot();
    await app.click(234, 974); await app.wait(300); await app.quiet();
    await onPage(app);
    // The theme's cards, Language, Reduce motion, the three ways to show replies, then Standard and Wide.
    for (let i = 0; i < 10; i += 1) await app.page.keyboard.press("Tab");
    await app.page.keyboard.press("Enter"); await app.wait(300); await app.quiet();
    await t.shot("picked");
    const picked = (await kept(app)).chatWidth;
    t.check(picked?.preset && picked.preset !== "standard", `a width is kept with Desktop's key, got ${JSON.stringify(picked)}`);
    await app.page.keyboard.press("Escape"); await app.until((now) => now.title === "Release plan"); await app.quiet();
    await t.shot("wider");
    t.check(!before.equals(await app.page.screenshot()), "the chat is wider");
    // Another tab goes back to Standard.
    const other = await app.page.context().newPage();
    await other.goto(`${t.gateway.origin}/boot.js`);
    await other.evaluate(() => localStorage.setItem("nexus.settings", JSON.stringify({ chatWidth: { preset: "standard" } })));
    await other.close(); await app.wait(500); await app.quiet();
    await t.shot("standard again");
    t.check(before.equals(await app.page.screenshot()), "a pick in another tab holds here at once");
  },

  async "where nexus.inc still has them"(t) {
    t.gateway.boot.owns = t.gateway.boot.owns.slice(0, 2);
    const app = await t.open("/acme/sessions/cs_1");
    await app.quiet();
    const loads = app.page.waitForNavigation({ timeout: 8_000 });
    await app.click(...GEAR);
    await loads;
    t.check(app.url === SETTINGS, `the gear loads nexus.inc's own page, got ${app.url}`);
  },

  async "a page that nexus.inc draws"(t) {
    const app = await t.open(SETTINGS);
    await app.quiet();
    const asked = app.page.waitForRequest((request) => request.isNavigationRequest(), { timeout: 8_000 });
    // Integrations, the row under Preferences.
    await app.click(100, 218);
    const { pathname } = new URL((await asked).url());
    t.check(pathname === "/app/acme/settings/connectors", `the row leads to nexus.inc's page, got ${pathname}`);
  },

  async "the organization's repositories"(t) {
    const app = await t.open("/acme/settings/repositories");
    await app.quiet(); await t.shot("repositories");
    t.check(app.url === "/acme/settings/repositories", `the address holds, got ${app.url}`);
    const read = t.gateway.log.filter((call) => call.path.startsWith("/v1/github/")).map((call) => call.path).sort();
    t.check(read.join() === "/v1/github/app,/v1/github/repositories", `each is read once, got ${read}`);
    // The list's Preferences, then Back.
    await app.click(100, 182); await app.wait(300); await app.quiet();
    t.check(app.url === SETTINGS, `the list opens the page in place, got ${app.url}`);
    await app.page.goBack(); await app.wait(300); await app.quiet();
    t.check(app.url === "/acme/settings/repositories", `Back opens Repositories again, got ${app.url}`);
    // Its first read fails, and Try again reads all of it.
    t.gateway.faults.push({ method: "GET", route: /^\/v1\/github\/repositories$/, times: 1, delayMs: 0, status: 500, body: { error: { message: "Down" } } });
    await app.page.reload(); await app.ready(); await app.quiet(); await t.shot("it did not load");
  },

  async "repositories that nexus.inc keeps"(t) {
    t.gateway.boot.owns = t.gateway.boot.owns.filter((page) => page.pattern !== "/settings/repositories");
    const app = await t.open(SETTINGS);
    await app.quiet();
    await app.page.keyboard.type("repositories"); await app.wait(300); await app.quiet(); await t.shot("found");
    const asked = app.page.waitForRequest((request) => request.isNavigationRequest(), { timeout: 8_000 });
    await app.page.keyboard.press("Enter");
    const { pathname } = new URL((await asked).url());
    t.check(pathname === "/app/acme/settings/repositories", `it opens nexus.inc's page, got ${pathname}`);
  },

  async "on a phone"(t) {
    const app = await t.open(SETTINGS, { context: PHONE });
    await app.quiet(); await t.shot("page");
    await app.page.touchscreen.tap(24, 22); await app.wait(300); await app.quiet();
    await t.shot("list");
    t.check(app.url === SETTINGS, "the list is Settings' own");
  },

  async "a search over the list"(t) {
    const app = await t.open(SETTINGS);
    await app.quiet();
    // The search has the keys as Settings open.
    await app.page.keyboard.type("width"); await app.wait(300); await app.quiet(); await t.shot("found");
    await app.page.keyboard.press("Enter"); await app.wait(400); await t.shot("the setting is marked");
    t.check(app.url === SETTINGS, "a setting on this page opens nothing else");
    await app.quiet();
    // Its first control has the keys: Standard, then Wide.
    await app.page.keyboard.press("Tab"); await app.page.keyboard.press("Enter"); await app.wait(300);
    t.check((await kept(app)).chatWidth?.preset === "wide", `the found setting has the keys, got ${JSON.stringify(await kept(app))}`);
    // The key the search shows.
    await onPage(app); await app.page.keyboard.press("/"); await app.wait(100);
    await app.page.keyboard.press("Control+a"); await app.page.keyboard.type("integr"); await app.wait(300); await app.quiet(); await t.shot("a page");
    const asked = app.page.waitForRequest((request) => request.isNavigationRequest(), { timeout: 8_000 });
    await app.page.keyboard.press("Enter");
    const { pathname } = new URL((await asked).url());
    t.check(pathname === "/app/acme/settings/connectors", `a page of nexus.inc's opens there, got ${pathname}`);
  },

  async "search over Settings"(t) {
    const app = await t.open(SETTINGS);
    await app.until((text) => text.title === "Settings"); await app.quiet();
    await app.page.keyboard.press("Control+k"); await app.wait(500); await app.quiet(); await t.shot("search");
    await app.page.keyboard.press("Escape"); await app.wait(400);
    t.check(app.url === SETTINGS, `the first Escape closes the search, got ${app.url}`);
    await app.page.keyboard.press("Escape");
    const back = await app.until((text) => text.title !== "Settings");
    t.check(app.url === "/acme" && back.title === "New chat", `the second one leaves Settings, got ${app.url}, "${back.title}"`);
  },
};
