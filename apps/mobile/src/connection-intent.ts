import type { CoreClient } from "@nexus/kit";
import type { CloudAttachment } from "./cloud-attachments";

const identities = new WeakMap<CoreClient, number>();
let nextIdentity = 0;
export function clientIdentity(core: CoreClient): number {
  const held = identities.get(core);
  if (held !== undefined) return held;
  const identity = ++nextIdentity;
  identities.set(core, identity);
  return identity;
}

/** A Cloud launch can prefill the form (text, repository, attachments) without putting the draft in the route. */
type CloudDraft = { text: string; repo?: string; attachments?: readonly CloudAttachment[]; started?: () => void };
const cloudDrafts = new WeakMap<CoreClient, CloudDraft>();
export function keepCloudDraft(core: CoreClient, draft: CloudDraft): void {
  cloudDrafts.set(core, draft);
}
export function cloudDraft(core: CoreClient) { return cloudDrafts.get(core); }
export function forgetCloudDraft(core: CoreClient, draft: ReturnType<typeof cloudDraft>): void {
  if (cloudDrafts.get(core) === draft) cloudDrafts.delete(core);
}
