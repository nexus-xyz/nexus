import { useEffect, useSyncExternalStore } from "react";
import { assistantNameEpoch, assistantNameOf, known, nameOf, setName, subscribe } from "@/assistant-name";
import { useAuth, useStored } from "@/auth";

/** Accounts whose profile this sign-in has asked for already: `<sign-in>:<org>`. */
const asked = new Set<string>();

/**
 * The Assistant's name: the person's choice, Nexus by default (`assistant-name.ts`). The first reader in a
 * sign-in reads the person's own agent profile once, through the sign-in's Gateway client, and keeps the name on the
 * device for the next start. A Gateway without profiles, or a failed read, leaves Nexus (rule 8). A reply that comes
 * after a sign-out is dropped: it is the previous person's name.
 */
export function useAssistantName(): string {
  const { core, org } = useAuth();
  const kept = useStored<string>("cache", "assistant-name");
  const name = useSyncExternalStore(subscribe, () => nameOf(org));

  useEffect(() => {
    if (!org) return;
    const epoch = assistantNameEpoch();
    const key = `${epoch}:${org}`;
    if (asked.has(key)) return;
    asked.add(key);
    const last = kept.load();
    if (last && !known(org)) setName(org, last);
    const list = core && typeof core.listAgentProfiles === "function" ? core.listAgentProfiles() : undefined;
    list?.then(
      (profiles) => {
        if (assistantNameEpoch() !== epoch) return;
        const read = assistantNameOf(profiles.data);
        setName(org, read);
        kept.save(read);
      },
      () => {
        // A Gateway without profiles answers 404: the name stays as it was. Ask again on the next start.
        asked.delete(key);
      },
    );
  }, [core, org, kept]);

  return name;
}
