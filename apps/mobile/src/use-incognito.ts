import { useCallback, useEffect, useRef, useState } from "react";
import { AppState } from "react-native";
import type { useCore } from "@/auth";
import { IDLE_MS, idleOver, incognitoToggle, type IncognitoToggle } from "@/incognito";

type Core = ReturnType<typeof useCore>;
// One read per signed-in client, as the model catalog: the policy barely changes, and every new chat reads it.
const policies = new WeakMap<Core, Promise<IncognitoToggle>>();

/**
 * The incognito toggle the organization allows. Hidden until Gateway answers, and when it fails or does not report
 * `incognito`. Nothing is kept on the device.
 */
export function useIncognitoPolicy(core: Core): IncognitoToggle {
  const [toggle, setToggle] = useState<IncognitoToggle>("hidden");
  useEffect(() => {
    let active = true;
    let policy = policies.get(core);
    if (!policy) {
      policy = core.orgSettings().then((settings) => incognitoToggle(settings.incognito), () => "hidden" as const);
      policies.set(core, policy);
    }
    void policy.then((next) => {
      if (active) setToggle(next);
    });
    return () => {
      active = false;
    };
  }, [core]);
  return toggle;
}

/**
 * Ends an incognito chat after `IDLE_MS` with no activity: by a timer in the foreground, and on coming back to the
 * foreground, since timers do not run in the background. `touch` marks activity (a question, an answer).
 */
export function useIncognitoIdle(active: boolean, onEnd: () => void): () => void {
  const lastActive = useRef(Date.now());
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const end = useRef(onEnd);
  end.current = onEnd;
  const arm = useCallback(() => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => end.current(), IDLE_MS);
  }, []);
  const touch = useCallback(() => {
    lastActive.current = Date.now();
    if (active) arm();
  }, [active, arm]);
  useEffect(() => {
    if (!active) return;
    lastActive.current = Date.now();
    arm();
    const listener = AppState.addEventListener("change", (state) => {
      if (state === "active" && idleOver(lastActive.current, Date.now())) end.current();
    });
    return () => {
      clearTimeout(timer.current);
      listener.remove();
    };
  }, [active, arm]);
  return touch;
}
