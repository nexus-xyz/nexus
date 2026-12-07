import type { CoreClient } from "@nexus/kit";
import { useFocusEffect } from "expo-router";
import { useCallback, useEffect, useMemo, useSyncExternalStore } from "react";
import { AppState } from "react-native";
import { codeControlSession, type CodeControlSession, type Slot } from "./code-control";
import type { ReaderState } from "./code-sessions";
import { useComputerLink } from "./use-computer-links";

/**
 * `computerId`: the computer the session runs on, once its history names it. While a device link to it is live,
 * control state and commands go over the link (`code-control.ts`).
 */
export function useCodeControl(core: CoreClient, threadId: string, reader: Extract<ReaderState, { kind: "ready" }>["reader"], computerId?: string) {
  const { deviceId, holder } = reader;
  const session = useMemo(() => codeControlSession(core, threadId, { deviceId, holder }), [core, threadId, deviceId, holder]);
  const state = useSyncExternalStore(session.subscribe, session.snapshot, session.snapshot);
  const { links } = useComputerLink(computerId);
  useEffect(() => {
    session.attachLink(links, computerId);
    return () => session.attachLink(undefined, undefined);
  }, [session, links, computerId]);
  useFocusEffect(useCallback(() => {
    const update = () => AppState.currentState === "active" ? session.start() : session.pause();
    update();
    const listener = AppState.addEventListener("change", update);
    return () => {
      listener.remove();
      session.pause();
    };
  }, [session]));
  return { ...state, viewKey: session.viewKey, canStopChecking: (slot: Slot) => session.canStopChecking(slot), stopChecking: (slot: Slot) => session.stopChecking(slot),
    submit: (...args: Parameters<CodeControlSession["submit"]>) => session.submit(...args), retry: (slot: Slot) => session.retry(slot),
    canCancel: (slot: Slot) => session.canCancel(slot), cancel: (slot: Slot) => session.cancel(slot), recheck: (slot: Slot) => session.recheck(slot),
    attachWaits: session.attachWaits };
}
