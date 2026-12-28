import type { CoreClient } from "@nexus/kit";
import { useEffect, useMemo } from "react";
import { AppState } from "react-native";
import { openCloudSocket } from "./cloud-socket";
import { CloudSteer } from "./cloud-steer";
import { coreSessionCalls } from "./core-socket";

/** `web`: the Nexus web address of this sign-in. Without it, every call goes to the session's machine. */
export const createCloudSteer = (core: CoreClient, web?: string) =>
  new CloudSteer(core, openCloudSocket, undefined, web ? coreSessionCalls(core, web) : undefined);

/**
 * The screen's steering (`cloud-steer.ts`), one for each session and sign-in. Its streams close when the
 * screen goes, and when the app leaves the front; the next action opens them again.
 */
export function useCloudSteer(core: CoreClient, key: string, web?: string): CloudSteer {
  const steer = useMemo(() => createCloudSteer(core, web), [core, key, web]);
  useEffect(() => {
    const background = AppState.addEventListener("change", (state) => { if (state !== "active") steer.close(); });
    return () => { background.remove(); steer.dispose(); };
  }, [steer]);
  return steer;
}
