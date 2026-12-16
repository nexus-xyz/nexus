import type { CoreClient } from "@nexus/kit";
import { router } from "expo-router";
import { useEffect } from "react";
import { ensurePhoneDevice } from "./code-reader";
import { connectionIntent } from "./connection-intent";
import { needsFirstComputer, signedInNow, takeSignIn } from "./first-run-connect";
import { connectionSignal } from "./reconnect";

/** After a sign-in in this run, opens Connect a computer when the person has no computer connected (`first-run-connect.ts`). */
export function useFirstRunConnect(core: Pick<CoreClient, "e2eDevices" | "registerE2eDevice" | "computers"> | null | undefined): void {
  useEffect(() => {
    if (!core || !signedInNow()) return;
    // A pairing link opens Connect a computer itself.
    if (connectionIntent()) {
      takeSignIn();
      return;
    }
    let live = true;
    needsFirstComputer({
      phone: async () => {
        const phone = await ensurePhoneDevice(core);
        return { trust: phone.trust, trusted: phone.self?.state === "trusted" };
      },
      computers: async () => (await core.computers(connectionSignal())).computers.length,
    }).then(
      (needed) => {
        if (live && takeSignIn() && needed) router.push("/connect");
      },
      () => { if (live) takeSignIn(); },
    );
    return () => { live = false; };
  }, [core]);
}
