import { router } from "expo-router";
import { useEffect, useState } from "react";
import { sessionHref } from "./session-history";
import { useServedCloudSession } from "./use-session-server";

/**
 * Opens cloud session `sessionId` on the served screen once the session server serves it, and says that it does.
 * `inUse`: a message in progress, or the start's files on their way. It keeps the person here, also after they are sent,
 * because the served screen gets neither the text and files nor the Retry. `undefined` asks nothing.
 */
export function useOpenServed(sessionId: string | undefined, inUse: boolean): boolean {
  const [usedFor, setUsedFor] = useState<string>();
  if (inUse && usedFor !== sessionId) setUsedFor(sessionId);
  const stays = inUse || (!!sessionId && usedFor === sessionId);
  const served = useServedCloudSession(stays ? undefined : sessionId);
  useEffect(() => {
    if (served && sessionId) router.replace(sessionHref({ id: sessionId, source: "synced" }));
  }, [served, sessionId]);
  return served;
}
