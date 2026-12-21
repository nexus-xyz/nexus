/**
 * Whether session keys move for this account: Gateway's `endToEnd` from `GET /v1/computers/consent`. In an organization
 * that is not end-to-end, the session server holds the person's sessions and no personal session gets a key, so the
 * phone neither waits for key copies nor asks the person to confirm an approver. Until Gateway answers, keys move, as
 * in an end-to-end organization: the sealed path stays.
 */
import type { CoreClient } from "@nexus/kit";
import { useEffect, useSyncExternalStore } from "react";
import { AppState } from "react-native";
import { useAuth } from "./auth";
import { consentHeaders } from "./server-consent";
import { phoneIdentity } from "./server-identity";

/** Gateway's answer for each signed-in client. A new organization is a new client. */
const answers = new WeakMap<CoreClient, boolean>();
const asking = new WeakSet<CoreClient>();
const listeners = new Set<() => void>();

/** Whether keys move, given Gateway's `endToEnd`: only a definite `false` stops them. */
export function keysMove(endToEnd: boolean | undefined): boolean {
  return endToEnd !== false;
}

/** Reads Gateway's answer once per client; a failed read is asked again on the next call. */
export async function readEndToEnd(core: CoreClient, gateway: string): Promise<void> {
  if (answers.has(core) || asking.has(core)) return;
  asking.add(core);
  try {
    const identity = await phoneIdentity(core);
    const record = await core.readServerConsent(await consentHeaders(core, gateway, identity));
    if (record) {
      answers.set(core, record.endToEnd);
      for (const listener of listeners) listener();
    }
  } catch {
    // Unknown stays unknown: keys keep moving.
  } finally {
    asking.delete(core);
  }
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Whether session keys move for the signed-in account (`keysMove`). Read again on return to the foreground. */
export function useKeysMove(): boolean {
  const { core, gateway } = useAuth();
  const endToEnd = useSyncExternalStore(subscribe, () => (core ? answers.get(core) : undefined), () => undefined);
  useEffect(() => {
    if (!core || !gateway) return;
    void readEndToEnd(core, gateway);
    const listener = AppState.addEventListener("change", (next) => { if (next === "active") void readEndToEnd(core, gateway); });
    return () => listener.remove();
  }, [core, gateway]);
  return keysMove(endToEnd);
}
