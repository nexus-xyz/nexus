// The account switcher at the top of the sidebar.
const SWITCHER = [110, 72];
/** The open menu, over the top of the sidebar. */
const MENU = { x: 0, y: 40, width: 300, height: 330 };

const open = async (t, app, act) => {
  const reads = t.gateway.orgReads;
  await act();
  await app.until(() => t.gateway.orgReads > reads);
  await app.quiet();
};

export default {
  async "switch account with a press"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.type("not sent yet"); await app.quiet();
    const look = async () => (await app.page.screenshot({ clip: MENU })).toString("base64");
    const closed = await look();
    await open(t, app, () => app.click(...SWITCHER));
    await t.shot("menu");
    t.check((await look()) !== closed, "a press opens the menu");
    await app.page.keyboard.press("Escape"); await app.quiet();
    await app.page.mouse.move(760, 300); await app.quiet();
    t.check((await look()) === closed, "Escape closes it, and the sidebar is as before");
    t.check(app.url.endsWith("/acme/sessions/cs_1"), `the page stays, got ${app.url}`);
    await open(t, app, () => app.click(...SWITCHER));
    // Personal, Acme, Beta Labs: the rows under the title.
    await app.click(110, 232);
    await app.page.waitForURL((url) => url.pathname === "/beta-labs", { timeout: 15_000 });
    await app.ready(); await app.quiet();
    t.check(t.gateway.files.includes("/app/beta-labs"), "nexus.inc says where the other account lives");
    t.check(t.gateway.org === "beta-labs", `it signs in to the other account, got ${t.gateway.org}`);
    await t.shot("the other account");
    await app.back(); await app.page.waitForURL(/\/acme/, { timeout: 15_000 });
    await app.ready();
    await app.until((x) => x.title === "Release plan");
    t.check((await app.draft()).includes("not sent yet"), "Back has the first account's chat, with its unsent text");
  },

  async "switch account with the keyboard"(t) {
    const app = await t.open("/acme");
    const keys = (await app.mac()) ? "Control+Meta+o" : "Control+Alt+o";
    await open(t, app, () => app.page.keyboard.press(keys));
    await t.shot("menu");
    await app.page.keyboard.press("1");
    await app.page.waitForURL(/\/sam$/, { timeout: 15_000 });
    await app.ready(); await app.quiet();
    await t.shot("personal");
    t.check(t.gateway.org === "sam", `1 opens the first account, got ${t.gateway.org}`);
  },
};
