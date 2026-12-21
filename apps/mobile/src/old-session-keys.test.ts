import { beforeEach, expect, it, vi } from "vitest";

const keychain = vi.hoisted(() => ({ items: new Map<string, string>(), remove: vi.fn() }));
vi.mock("expo-secure-store", () => ({ AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY: "device-only", deleteItemAsync: keychain.remove }));
vi.mock("./development", () => ({ DEVELOPMENT_NAMESPACE: "" }));

const { forgetOldSessionKeys } = await import("./old-session-keys");

beforeEach(() => {
  keychain.items = new Map([["nexus.auth", "{}"], ["nexus.device-key.v1", "k"], ["nexus.remote-control-consent.v1", "on"], ["nexus.remote-control-consent.v2", "{}"]]);
  keychain.remove.mockImplementation(async (key: string) => void keychain.items.delete(key));
});

it("removes the device key and the Remote control answers an earlier build kept, and nothing else", async () => {
  await forgetOldSessionKeys();
  expect([...keychain.items.keys()]).toEqual(["nexus.auth"]);
});

it("stays quiet when the Keychain refuses, and still removes the rest", async () => {
  keychain.remove.mockImplementation(async (key: string) => {
    if (key === "nexus.device-key.v1") throw new Error("Keychain locked");
    keychain.items.delete(key);
  });
  await expect(forgetOldSessionKeys()).resolves.toBeUndefined();
  expect([...keychain.items.keys()]).toEqual(["nexus.auth", "nexus.device-key.v1"]);
});
