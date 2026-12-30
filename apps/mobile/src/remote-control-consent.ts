import type { ServerConsent } from "@nexus/kit/session-server-protocol";

/**
 * The person's one "Enable Remote control on this phone?" consent. It is the gate for Gateway's session server: before
 * it, the phone reads and steers sessions through the sealed path and the device links; after it, through the session
 * server. It is kept on this phone only, and only the person's own tap sets it. Nothing Gateway answers sets or clears
 * it: signing out on this phone clears it, with the device key. "Not now" is kept too, so the prompt does not come back
 * on launch; the Remote control row in Settings turns it on or off.
 */
export interface ConsentAlert {
  title: string;
  body: string;
  buttons: { text: string; style?: "cancel"; onPress?: () => void }[];
}

/** The one prompt, with the storage disclosure. Consent is given only with Enable. */
export function consentAlert(enable: () => void): ConsentAlert {
  return {
    title: "Enable Remote control on this phone?",
    body: "Nexus servers store your sessions, encrypted at rest and in transit, so any device you sign in on can show and control them. Nexus staff can't read them except to keep the service running or when the law requires it.",
    buttons: [{ text: "Not now", style: "cancel" }, { text: "Enable", onPress: enable }],
  };
}

/**
 * The prompt on its own, once per launch and organization: done only once Gateway answered. Without an answer
 * (offline), `run` asks Gateway again on its next call, on the foreground or when the network returns.
 */
export function launchPrompt() {
  let done = false;
  let busy = false;
  return {
    async run(read: () => Promise<ServerConsent | undefined>, decide: (server: ServerConsent) => void) {
      if (done || busy) return;
      busy = true;
      try {
        const server = await read().catch(() => undefined);
        if (server === undefined) return;
        done = true;
        decide(server);
      } finally {
        busy = false;
      }
    },
  };
}

/**
 * Whether to show the prompt on its own, at launch. Only this phone's own consent counts: Gateway's `acceptedAt` from an
 * earlier sign-in does not turn it on. The prompt waits for Gateway's answer (`server`): an end-to-end account stays
 * sealed and is never asked.
 */
export function shouldAsk(given: boolean | undefined, declined: boolean, server: ServerConsent | undefined): boolean {
  return given === false && !declined && server !== undefined && !server.endToEnd;
}

/** Off in Settings: no consent kept on this phone and no prompt on launch, then Gateway's record goes. Never a sign-out. */
export async function turnOff(store: Pick<ConsentStore, "decline">, withdraw: () => Promise<void>): Promise<void> {
  await store.decline();
  await withdraw();
}

/**
 * Where the consent is kept: the Keychain or the Android Keystore in the app (`remote-control-consent-store.ts`).
 * `on` (Enable), `declined` ("Not now", or Off in Settings), or nothing yet.
 */
export type KeptConsent = "on" | "declined" | undefined;

/**
 * Consent is kept per account: a Gateway, an organization and a person (`consentAccount`). Another organization is
 * another account, so the phone asks again there and never records consent in an organization the person did not
 * enable it for.
 */
export interface ConsentStorage {
  read(account: string): Promise<KeptConsent>;
  write(account: string, value: "on" | "declined"): Promise<void>;
  /** Every account's answer: sign-out on this phone. */
  clear(): Promise<void>;
}

/** The account a consent belongs to; `undefined` until the sign-in names its organization and its person. */
export function consentAccount(signIn: { gateway: string; tenant?: string; user?: string } | null | undefined): string | undefined {
  if (!signIn?.tenant || !signIn.user) return undefined;
  return JSON.stringify([signIn.gateway.replace(/\/+$/, ""), signIn.tenant, signIn.user]);
}

/** The signed-in account's consent as the app reads it: `undefined` until the stored value is read. */
export interface ConsentStore {
  given(): boolean | undefined;
  /** The person said no on this phone: the prompt does not come back on its own. Settings can still turn it on. */
  declined(): boolean;
  /** The signed-in account (`consentAccount`); `undefined` signed out, or before the account is known. */
  setAccount(account: string | undefined): void;
  load(): Promise<void>;
  /** The person tapped Enable. Refused with no account. */
  grant(): Promise<boolean>;
  /** "Not now", or Off in Settings: no consent, and no prompt on launch. */
  decline(): Promise<void>;
  /** Sign-out on this phone: the next person is asked. */
  forget(): Promise<void>;
  subscribe(listener: () => void): () => void;
}

export function consentStore(storage: ConsentStorage): ConsentStore {
  let account: string | undefined;
  let kept: KeptConsent | "unread" = "unread";
  let loading: Promise<void> | undefined;
  /** Counts the person's choices, sign-out and account changes, so a read from before one is dropped. */
  let changes = 0;
  const listeners = new Set<() => void>();
  const notify = () => { for (const listener of listeners) listener(); };
  const set = (value: KeptConsent) => {
    if (kept === value) return;
    kept = value;
    notify();
  };
  /** The person's choice: kept now, and no read from before it counts. */
  const choose = async (value: KeptConsent, save: () => Promise<void>) => {
    changes++;
    loading = Promise.resolve();
    set(value);
    await save();
  };
  const load = () => {
    // A read that fails asks again: the phone never turns Remote control on without the stored consent. A read that
    // ends after the person's choice, a sign-out or an account change is stale: it changes nothing.
    if (!account) return Promise.resolve();
    if (!loading) {
      const read = changes;
      loading = storage.read(account).then((value) => { if (read === changes) set(value); }, () => { if (read === changes) set(undefined); });
    }
    return loading;
  };
  return {
    given: () => (kept === "unread" ? undefined : kept === "on"),
    declined: () => kept === "declined",
    setAccount(next) {
      if (next === account) return;
      // The answer goes at once, so nothing reads the last account's consent for this one. The app sets the account
      // while it renders, so the listeners hear it after.
      account = next;
      changes++;
      loading = undefined;
      kept = "unread";
      queueMicrotask(notify);
      void load();
    },
    load,
    async grant() {
      const at = account;
      if (!at) return false;
      await storage.write(at, "on");
      // The account changed while it was written: the answer stays with the account it was given for.
      if (at !== account) return false;
      await choose("on", async () => undefined);
      return true;
    },
    async decline() {
      const at = account;
      if (at) await choose("declined", () => storage.write(at, "declined"));
    },
    forget: () => choose(undefined, () => storage.clear()),
    subscribe(listener) {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
  };
}
