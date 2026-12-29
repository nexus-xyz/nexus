import { describe, expect, it, vi } from "vitest";
import {
  consentAccount, consentStore, type ConsentStorage, type KeptConsent, launchPrompt, shouldAsk, turnOff,
} from "./remote-control-consent";

const now = Date.parse("2026-12-16T12:00:00Z");
const ACCOUNT = consentAccount({ gateway: "https://gateway.test/", tenant: "ten_a", user: "usr_1" })!;
const OTHER_ORG = consentAccount({ gateway: "https://gateway.test", tenant: "ten_b", user: "usr_1" })!;

/** The Keychain item: each account's answer. `stored` is the signed-in account's. */
function memory(stored: KeptConsent = undefined, failRead = false) {
  const storage = {
    values: new Map<string, KeptConsent>(stored ? [[ACCOUNT, stored]] : []),
    get value() { return storage.values.get(ACCOUNT); },
    read: vi.fn(async (account: string): Promise<KeptConsent> => { if (failRead) throw new Error("Keychain locked"); return storage.values.get(account); }),
    write: vi.fn(async (account: string, value: "on" | "declined") => { storage.values.set(account, value); }),
    clear: vi.fn(async () => { storage.values.clear(); }),
  };
  return storage;
}

/** A store signed in to {@link ACCOUNT}. */
function signedIn(storage: ConsentStorage) {
  const store = consentStore(storage);
  store.setAccount(ACCOUNT);
  return store;
}

describe("consentStore", () => {
  it("is unknown until read, then follows what this phone stored", async () => {
    const store = signedIn(memory("on"));
    expect(store.given()).toBeUndefined();
    await store.load();
    expect(store.given()).toBe(true);
  });

  it("asks again in another organization, and records nothing until signed in to one", async () => {
    const storage = memory("on");
    const store = consentStore(storage);
    expect(await store.grant()).toBe(false);
    store.setAccount(ACCOUNT);
    await store.load();
    expect(store.given()).toBe(true);
    // The switch drops the answer at once, before the new organization's client exists.
    store.setAccount(OTHER_ORG);
    expect(store.given()).toBeUndefined();
    await store.load();
    expect(store.given()).toBe(false);
    expect(store.declined()).toBe(false);
    await store.decline();
    expect(storage.values.get(OTHER_ORG)).toBe("declined");
    expect(storage.values.get(ACCOUNT)).toBe("on");
  });

  it("reads a failed Keychain read as no consent", async () => {
    const store = signedIn(memory("on", true));
    await store.load();
    expect(store.given()).toBe(false);
    expect(store.declined()).toBe(false);
  });

  it("keeps \"Not now\" across launches, and a later Enable replaces it", async () => {
    const storage = memory();
    await signedIn(storage).decline();
    const relaunched = signedIn(storage);
    await relaunched.load();
    expect(relaunched.given()).toBe(false);
    expect(relaunched.declined()).toBe(true);

    expect(await relaunched.grant()).toBe(true);
    expect(storage.value).toBe("on");
    expect(relaunched.declined()).toBe(false);
  });

  it("stores the person's Enable, and tells its listeners", async () => {
    const storage = memory();
    const store = signedIn(storage);
    await store.load();
    const heard = vi.fn();
    store.subscribe(heard);

    expect(store.given()).toBe(false);
    expect(await store.grant()).toBe(true);
    expect(storage.value).toBe("on");
    expect(store.given()).toBe(true);
    expect(heard).toHaveBeenCalledTimes(1);
  });

  it("forgets on sign-out, even when a read from before it ends later", async () => {
    const storage = memory("on");
    let finish: (value: KeptConsent) => void = () => undefined;
    storage.read.mockImplementationOnce(() => new Promise<KeptConsent>((resolve) => { finish = resolve; }));
    const store = signedIn(storage);
    const reading = store.load();
    await store.forget();
    finish("on");
    await reading;
    expect(storage.value).toBeUndefined();
    expect(store.given()).toBe(false);
    expect(store.declined()).toBe(false);
  });
});

describe("shouldAsk", () => {
  const sealed = { acceptedAt: null, endToEnd: true };
  const open = { acceptedAt: null, endToEnd: false };

  it("never asks an end-to-end account, nor before Gateway answers", () => {
    expect(shouldAsk(false, false, sealed)).toBe(false);
    expect(shouldAsk(false, false, undefined)).toBe(false);
    expect(shouldAsk(false, false, open)).toBe(true);
  });

  it("asks when Gateway kept an earlier consent but this phone has none", () => {
    expect(shouldAsk(false, false, { acceptedAt: now - 60_000, endToEnd: false })).toBe(true);
  });

  it("does not ask again after \"Not now\", with consent, or before the phone read its own", () => {
    expect(shouldAsk(false, true, open)).toBe(false);
    expect(shouldAsk(true, false, open)).toBe(false);
    expect(shouldAsk(undefined, false, open)).toBe(false);
  });
});

describe("launchPrompt", () => {
  it("asks Gateway again after it did not answer, and decides once it did", async () => {
    const prompt = launchPrompt();
    const decide = vi.fn();
    await prompt.run(async () => { throw new Error("offline"); }, decide);
    await prompt.run(async () => undefined, decide);
    expect(decide).not.toHaveBeenCalled();
    const open = { acceptedAt: null, endToEnd: false };
    await prompt.run(async () => open, decide);
    await prompt.run(async () => open, decide);
    expect(decide).toHaveBeenCalledTimes(1);
    expect(decide).toHaveBeenCalledWith(open);
  });
});

describe("turnOff", () => {
  it("drops the consent on this phone, then withdraws it on Gateway", async () => {
    const storage = memory("on");
    const store = signedIn(storage);
    await store.load();
    const withdraw = vi.fn(async () => {
      // Gateway hears of it only after this phone stopped using it.
      expect(store.given()).toBe(false);
    });
    await turnOff(store, withdraw);
    expect(withdraw).toHaveBeenCalledTimes(1);
    expect(storage.value).toBe("declined");
    expect(store.declined()).toBe(true);
  });
});
