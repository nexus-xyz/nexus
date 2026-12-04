/**
 * This phone says it is here while the app is in the foreground, so the person's computers can show it as online
 * (`@nexus/kit/device-presence`). Each heartbeat is signed by this phone's device key: no other device can send one
 * for it. The first goes out at once, on launch, after sign-in and on each return to the foreground; the rest every
 * `HEARTBEAT_MS`. Nothing goes out in the background.
 */
import { CoreError } from "@nexus/kit";
import type { ComputerScope } from "@nexus/kit/computer-types";
import { HEARTBEAT_MS, signDevicePresence } from "@nexus/kit/device-presence";
import type { DeviceKey } from "@nexus/kit/e2e";
import { useEffect } from "react";
import { AppState } from "react-native";
import { useAuth } from "./auth";
import { computerAccount } from "./computers";
import { connectionSignal } from "./reconnect";

export interface PhoneSender {
  scope: ComputerScope;
  sender: { deviceId: string; holder: DeviceKey };
}

/**
 * One heartbeat at a time for this sign-in. It reads the phone's account once and keeps it while heartbeats go
 * through. A failure reads it again next time: the phone may be approved or paired by then. A Gateway without the
 * route (404 with no `device_not_found`) ends the heartbeats: the next sign-in tries again.
 * @returns whether to send the next one.
 */
export function phoneHeartbeat(deps: {
  account: () => Promise<PhoneSender>;
  publish: (deviceId: string, beat: Awaited<ReturnType<typeof signDevicePresence>>) => Promise<unknown>;
  now?: () => number;
}): () => Promise<boolean> {
  const now = deps.now ?? Date.now;
  let account: Promise<PhoneSender> | undefined;
  let unsupported = false;
  return async () => {
    if (unsupported) return false;
    try {
      account ??= deps.account();
      const { scope, sender } = await account;
      await deps.publish(sender.deviceId, await signDevicePresence(sender.holder, scope, sender.deviceId, now()));
      return true;
    } catch (error) {
      account = undefined;
      if (error instanceof CoreError && error.status === 404 && error.code !== "device_not_found") unsupported = true;
      return !unsupported;
    }
  };
}

/** Sends `beat` now and then every `every` ms while started. `stop` cancels the next one; a later `start` sends at once. */
export function heartbeatLoop(beat: () => Promise<boolean>, every = HEARTBEAT_MS) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let run = 0;
  let running = false;
  const tick = async (current: number) => {
    const next = await beat();
    if (current === run && running && next) timer = setTimeout(() => void tick(current), every);
  };
  return {
    start() {
      if (running) return;
      running = true;
      void tick(++run);
    },
    stop() {
      running = false;
      run++;
      clearTimeout(timer);
    },
  };
}

/** Heartbeats for the signed-in person while the app is in the foreground. */
export function usePhonePresence(): void {
  const { core, gateway } = useAuth();
  useEffect(() => {
    if (!core || !gateway) return;
    const loop = heartbeatLoop(phoneHeartbeat({
      account: () => computerAccount(core, gateway),
      publish: (deviceId, beat) => core.publishDevicePresence(deviceId, beat, connectionSignal()),
    }));
    const follow = (state: string | null | undefined) => (state === "active" ? loop.start() : loop.stop());
    follow(AppState.currentState);
    const subscription = AppState.addEventListener("change", follow);
    return () => {
      subscription.remove();
      loop.stop();
    };
  }, [core, gateway]);
}
