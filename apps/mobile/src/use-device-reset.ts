import type { CoreClient, DeviceReset } from "@nexus/kit";
import { thisDevice } from "@nexus/kit/pairing";
import { router } from "expo-router";
import { useEffect } from "react";
import { Alert, AppState } from "react-native";
import { useAuth } from "./auth";
import { loadDeviceKey } from "./device-key";
import { COMPUTER_SESSIONS_ON_PHONE } from "./phone-sessions";
import { CANCEL_ELSEWHERE, cancelResetBody, phoneSigner, resetText, shownReset, type PhoneSigner } from "./device-reset";
import { readDevices } from "./remote-cache";
import { shownError } from "./shown-error";

/** A push about a reset (`devices.reset`) asks for a check now. */
const asks = new Set<() => void>();
export function checkDeviceReset(): void {
  for (const ask of asks) ask();
}

/** What showed this run of the app, so a return to the front does not ask twice; a push shows it again. */
const shown = new Set<string>();

/**
 * An admin's reset of the person's devices, read when the app opens, comes to the front, or a push about it lands. It
 * shows once as a system alert. This phone cancels it with its own trusted device's key; a phone with no such key says
 * to act from a trusted computer. None while the phone shows no computer sessions (`phone-sessions.ts`): the devices
 * list then gives this phone no key and no control to guard.
 */
export function useDeviceReset(): void {
  const { core } = useAuth();
  useEffect(() => {
    if (!core || !COMPUTER_SESSIONS_ON_PHONE) return;
    let current = true;
    let running = false;
    // A push tap that comes while a read runs, or before the app is in front, waits for the next check.
    let asked = false;
    const check = (again = false) => {
      asked ||= again;
      if (running || AppState.currentState !== "active") return;
      running = true;
      const shows = asked;
      asked = false;
      void read(core, shows, () => current).catch(() => undefined).finally(() => {
        running = false;
        if (asked && current) check();
      });
    };
    const ask = () => check(true);
    asks.add(ask);
    check();
    const foreground = AppState.addEventListener("change", (state) => { if (state === "active") check(); });
    return () => { current = false; asks.delete(ask); foreground.remove(); };
  }, [core]);
}

async function read(core: CoreClient, again: boolean, current: () => boolean): Promise<void> {
  // An older Gateway has no reset route: nothing to show.
  const reset = await core.e2eDeviceReset().then((answer) => shownReset(answer.reset), () => undefined);
  if (!reset) return;
  if (!again && shown.has(reset.id)) return;
  const [holder, list] = await Promise.all([loadDeviceKey(), readDevices(core)]);
  const self = holder ? thisDevice(list.devices, holder) : undefined;
  if (!current()) return;
  shown.add(reset.id);
  showReset(core, reset, phoneSigner(self, holder));
}

function showReset(core: CoreClient, reset: DeviceReset, signer: PhoneSigner | undefined) {
  const text = resetText(reset);
  if (!signer) {
    return Alert.alert("Device reset", `${text}\n\n${CANCEL_ELSEWHERE}`, [
      { text: "Later", style: "cancel" },
      { text: "Recover device access", onPress: () => router.push("/recover-device") },
    ]);
  }
  Alert.alert("Device reset", text, [
    { text: "Later", style: "cancel" },
    { text: "Cancel reset", style: "destructive", onPress: () => void act("Couldn't cancel the reset", async () => core.cancelE2eDeviceReset(await cancelResetBody(signer, reset.id))) },
  ]);
}

async function act(title: string, run: () => Promise<unknown>) {
  try {
    await run();
  } catch (e) {
    Alert.alert(title, shownError(e));
  }
}
