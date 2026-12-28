import { newIdempotencyKey } from "@nexus/kit";
import { RelayError } from "@nexus/kit/cloud-relay";

/**
 * The id of each session's last message to a host, kept while its answer is lost, so a retry of the same text is the
 * same message (nexus-workbench `send_once`). An older host ignores the id.
 */
export class MessageKeys {
  private readonly held = new Map<string, { text: string; key: string }>();

  async send(threadId: string, text: string, send: (key: string) => Promise<unknown>): Promise<void> {
    const last = this.held.get(threadId);
    const key = last?.text === text ? last.key : newIdempotencyKey();
    this.held.set(threadId, { text, key });
    try {
      await send(key);
    } catch (error) {
      // The host refused it, and may keep the id of a message it dropped. The next try is a new message.
      if (error instanceof RelayError && error.kind === "host") this.held.delete(threadId);
      throw error;
    }
    this.held.delete(threadId);
  }
}
