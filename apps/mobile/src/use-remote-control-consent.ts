/**
 * Asks once per launch, after sign-in: "Enable Remote control on this phone?" (`remote-control-consent.ts`). With a
 * sign-in older than 18 hours, it asks the person to sign in again first; that renews the sign-in in place
 * (`sign-in-again.ts`), and turns Remote control on. Enable also records the consent on Gateway
 * (`use-session-server.ts`).
 */
import { useEffect, useRef, useSyncExternalStore } from "react";
import { Alert, Platform } from "react-native";
import type { Provider } from "./app-sign-in";
import { useAuth } from "./auth";
import { consentAlert, consentStep } from "./remote-control-consent";
import { remoteControlConsent } from "./remote-control-consent-store";

/** The sign-in screen's ways in (`app/sign-in.tsx`). */
const METHODS: Provider[] = Platform.OS === "ios" ? ["apple", "google", "email"] : ["google", "email"];

export function useRemoteControlConsent() {
  const { core, signedInAt, provider, signInAgain } = useAuth();
  const given = useSyncExternalStore(remoteControlConsent.subscribe, remoteControlConsent.given, () => undefined);
  // Once per launch: "Not now" waits for the next launch.
  const asked = useRef(false);
  useEffect(() => {
    if (core) void remoteControlConsent.load();
  }, [core]);
  useEffect(() => {
    if (!core || given !== false || asked.current) return;
    asked.current = true;
    const step = consentStep(false, signedInAt, Date.now());
    if (step === "on") return;
    const alert = consentAlert(step, provider, METHODS, {
      enable: () => void remoteControlConsent.grant(signedInAt, Date.now()).catch(() => undefined),
      signInAgain: (chosen) => {
        signInAgain(chosen)
          // The person asked to turn it on: the renewed sign-in is fresh.
          .then((renewed) => renewed && remoteControlConsent.grant(new Date().toISOString(), Date.now()))
          .catch((e: unknown) => Alert.alert("Couldn't sign in again", e instanceof Error ? e.message : String(e)));
      },
    });
    Alert.alert(alert.title, alert.body, alert.buttons);
  }, [core, given, signedInAt, provider, signInAgain]);
}
