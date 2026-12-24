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

  it("offers Apple on Android, after Google", () => {
    expect(signInMethods("android")).toEqual(["google", "apple", "email"]);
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
// it must offer another way to the same account. Every phone now offers Apple, so an account made with Apple on the
// iPhone has the same button on Android.
it("an account made with Apple on the iPhone has a way in on every phone", () => {
  for (const os of ["ios", "android"]) expect(signInMethods(os)).toContain("apple");
});

// Expected to fail: the iPhone's Sign-in methods row opens the account page in Safari with no Nexus session, so the
// person signs in again before they can add Google or the email code. When the row opens the page signed in, this
// test passes, `it.fails` reports it, and that PR changes `it.fails` to `it`.
it.fails("the iPhone's Sign-in methods row opens the account page signed in", async () => {
  native.platform.OS = "ios";
  await openSignInMethods(UI);
  const opened = native.openURL.mock.calls[0]?.[0] ?? native.openBrowserAsync.mock.calls[0]?.[0];
  expect(opened !== undefined && !Object.values(BARE_PAGE).includes(opened)).toBe(true);
});
