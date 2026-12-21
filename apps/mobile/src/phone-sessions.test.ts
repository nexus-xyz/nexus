import { afterEach, describe, expect, it, vi } from "vitest";
import { redirectSystemPath } from "./app/+native-intent";
import { connectionIntent, forgetConnectionIntent } from "./connection-intent";
import { phoneSessions } from "./phone-sessions";

vi.mock("react-native", () => ({ Platform: { OS: "ios" } }));
vi.mock("./app-sign-in", () => ({ isSignInReturn: (url: string) => url.startsWith("nexus://auth/callback") }));

afterEach(() => forgetConnectionIntent());

describe("a phone that shows cloud sessions and chats only", () => {
  it("lists chats and leaves out a computer's sessions", () => {
    const rows = [{ source: "chat", id: "c1" }, { source: "synced", id: "t1" }];
    expect(phoneSessions(rows)).toEqual([{ source: "chat", id: "c1" }]);
  });

  it("opens the app for a computer's pairing link, and keeps no invitation", () => {
    expect(redirectSystemPath({ path: "nexus://connect#invite=secret", initial: true })).toBe("/");
    expect(connectionIntent()).toBeUndefined();
  });
});
