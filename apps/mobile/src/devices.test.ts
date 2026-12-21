import { beforeEach, describe, expect, it, vi } from "vitest";

// One account on the iPhone and on Android. The phone's part: which sign-in methods each platform offers, and where
// Settings' "Sign-in methods" row sends the person to add one.
const native = vi.hoisted(() => ({
  platform: { OS: "ios" },
  openURL: vi.fn(async (_url: string) => true),
  openBrowserAsync: vi.fn(async (_url: string) => ({ type: "opened" })),
}));
vi.mock("react-native", () => ({ Linking: { openURL: native.openURL }, Platform: native.platform }));
vi.mock("expo-web-browser", () => ({ openBrowserAsync: native.openBrowserAsync }));
vi.mock("./build-hosts", () => ({ BUILD_HOSTS: {} }));

const { signInMethods } = await import("./app-sign-in");
const { openSignInMethods } = await import("./web-links");

const UI = "https://nexus.inc";
/** The account page with no session on it: what the system browser gets today. */
const BARE_PAGE = { ios: `${UI}/app/settings/account?via=ios#account-methods`, android: `${UI}/app/settings/account#account-methods` };

beforeEach(() => {
  vi.clearAllMocks();
  native.platform.OS = "ios";
});

describe("the sign-in methods each phone offers", () => {
  it("offers Apple on the iPhone, first", () => {
    expect(signInMethods("ios")).toEqual(["apple", "google", "email"]);
  });

  it("offers no Apple on Android, so an account made with Apple has no button there", () => {
    expect(signInMethods("android")).toEqual(["google", "email"]);
  });
});

describe("Settings' Sign-in methods row", () => {
  it.each(["ios", "android"] as const)("opens the bare account page in the system browser on %s, with no Nexus session", async (os) => {
    native.platform.OS = os;
    expect(await openSignInMethods(UI)).toBe(true);
    expect(native.openURL.mock.calls).toEqual([[BARE_PAGE[os]]]);
    expect(native.openBrowserAsync).not.toHaveBeenCalled();
  });

  it("says it opened nothing when the system browser refuses", async () => {
    native.openURL.mockRejectedValueOnce(new Error("no browser"));
    expect(await openSignInMethods(UI)).toBe(false);
  });
});

// Every device must give the person a way in to their account: when a phone lacks the method the account was made with,
// it must offer another way to the same account. On the phone, either Android offers Apple, or the iPhone's Sign-in
// methods row reaches the account page signed in, where the person adds Google or the email code.
//
// Expected to fail: open bug "an account made with Apple on the iPhone opens on no other device". Android has no Apple
// button, and the row opens the bare page in Safari, which has no Nexus session. When a fix lands, this test passes,
// `it.fails` reports it, and the fix PR changes `it.fails` to `it`.
it.fails("an account made with Apple on the iPhone has a way in on Android", async () => {
  const androidOffersApple = signInMethods("android").includes("apple");
  native.platform.OS = "ios";
  await openSignInMethods(UI);
  const opened = native.openURL.mock.calls[0]?.[0] ?? native.openBrowserAsync.mock.calls[0]?.[0];
  const iphoneOpensSignedIn = opened !== undefined && !Object.values(BARE_PAGE).includes(opened);
  expect(androidOffersApple || iphoneOpensSignedIn).toBe(true);
});
