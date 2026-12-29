import type { CoreClient } from "@nexus/kit";
import { router } from "expo-router";
import { useEffect } from "react";
import { Alert } from "react-native";
import type { CloudStartAttempt } from "./cloud-session-start";

/** What a Cloud start came to after the person left its form. */
export type LeftCloudStart = { kind: "started"; id: string } | { kind: "failed" | "unconfirmed"; message: string };

let signedIn: CoreClient | undefined;

/** Shows the result of a start whose form is gone. A result of another sign-in or organization shows nothing. */
export function reportCloudStart(core: CoreClient, result: LeftCloudStart): void {
  if (core !== signedIn) return;
  if (result.kind !== "started") {
    return Alert.alert(result.kind === "failed" ? "Cloud session didn't start" : "Cloud session may have started", result.message);
  }
  const { id } = result;
  Alert.alert("Cloud session started", undefined, [
    { text: "OK", style: "cancel" },
    { text: "Open", onPress: () => { if (core === signedIn) router.push({ pathname: "/cloud-sessions/[id]", params: { id } }); } },
  ]);
}

/** Render once for the signed-in app. An alert, because a toast goes away with the pages that show it. */
export function useCloudStartResults(core: CoreClient | null | undefined): void {
  useEffect(() => {
    signedIn = core ?? undefined;
    return () => { signedIn = undefined; };
  }, [core]);
}

/** The start that may have reached Gateway, for each sign-in: a new form with the same request sends the same key. */
const attempts = new WeakMap<CoreClient, CloudStartAttempt & { since: number }>();
/** Gateway keeps a key's answer for 24 hours. After that, the same request is a new session. */
const KEY_LASTS_MS = 24 * 60 * 60_000;
export function lastCloudStart(core: CoreClient): CloudStartAttempt | null {
  const held = attempts.get(core);
  return held && Date.now() - held.since < KEY_LASTS_MS ? held : null;
}
export function keepCloudStart(core: CoreClient, attempt: CloudStartAttempt): void {
  const held = attempts.get(core);
  attempts.set(core, { ...attempt, since: held?.id === attempt.id ? held.since : Date.now() });
}
/** `attempt` ended with `next`: null when its key is done. A newer start's key stays. */
export function settleCloudStart(core: CoreClient, attempt: CloudStartAttempt, next: CloudStartAttempt | null): void {
  if (!next && attempts.get(core)?.id === attempt.id) attempts.delete(core);
}
