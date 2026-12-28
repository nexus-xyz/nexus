import { newIdempotencyKey } from "@nexus/kit";
import { CallError, Client, type Runtime, type Transport } from "@nexus/kit/protocol/client";
import type { OperationName, Operations } from "@nexus/kit/protocol/types";
import { shownAs } from "./core-session";

/** Refusals that say nothing of the session itself: Gateway cannot reach its machine, or does not serve the call here. */
const ELSEWHERE = new Set([
  "unknown_call", "host_offline", "session_local", "session_not_found", "session_ended", "owner_only", "client_scope",
  "access_revoked", "invalid_token", "rate_limited",
]);

/** Nobody knows whether the change was made. */
const UNHEARD = "The answer was lost, so this may have been done. Check before you try again.";

/** How often a call goes out when no answer comes. A change keeps its key, so it counts once. */
const TRIES = 3;

type Rest<Name extends OperationName, Key extends string> = Omit<Operations[Name]["args"], "session" | Key>;

/**
 * Calls on one cloud session over the core protocol (docs/protocol), on a connection of their own that watches nothing:
 * for a screen that does not follow the session. `undefined`: Gateway did not do it, so use the older way. No React
 * Native, so vitest runs it.
 */
export class SessionCalls {
  private readonly protocol: Client;
  /** What Gateway offers, or undefined when the first connection failed. */
  private readonly features: Promise<readonly string[] | undefined>;

  constructor(readonly session: string, connection: { transport: Transport; token: string; version: string; runtime?: Runtime }) {
    this.protocol = new Client(
      { client: { name: "nexus-mobile", version: connection.version }, tokens: connection.token }, connection.transport, connection.runtime,
    );
    this.features = new Promise((resolve) => {
      const stop = this.protocol.statusChanges(({ kind }) => {
        if (kind === "connecting") return;
        resolve(kind === "up" ? this.protocol.hello()?.features : undefined);
        queueMicrotask(() => stop());
      });
    });
  }

  async offers(feature: string): Promise<boolean> {
    return !!(await this.features)?.includes(feature);
  }

  /** Reads something. A read that gets no answer can go the older way too. */
  async read<Name extends OperationName>(name: Name, args: Rest<Name, never>): Promise<Operations[Name]["answer"] | undefined> {
    try {
      return await this.ask(name, { ...args, session: this.session });
    } catch (error) {
      if (error instanceof CallError && !error.error) return undefined;
      throw shownAs(error);
    }
  }

  /** Changes something. When its answer is lost it may be done, so it throws: the older way could do it twice. */
  async change<Name extends OperationName>(name: Name, args: Rest<Name, "idempotencyKey">): Promise<Operations[Name]["answer"] | undefined> {
    try {
      return await this.ask(name, { ...args, session: this.session, idempotencyKey: newIdempotencyKey() });
    } catch (error) {
      if (error instanceof CallError && !error.error && error.kind !== "tooLarge") throw new Error(UNHEARD);
      throw shownAs(error);
    }
  }

  close(): void {
    this.protocol.close();
  }

  private async ask<Name extends OperationName>(name: Name, args: Record<string, unknown>): Promise<Operations[Name]["answer"] | undefined> {
    if (!await this.features) return undefined;
    for (let tries = 1; ; tries++) {
      try {
        return await this.protocol.request(name, args) as Operations[Name]["answer"];
      } catch (error) {
        if (!(error instanceof CallError)) throw error;
        if (error.code && ELSEWHERE.has(error.code)) return undefined;
        if (tries < TRIES && (error.kind === "timedOut" || error.kind === "lost")) continue;
        throw error;
      }
    }
  }
}

/** Opens the calls of a session that Gateway has, or undefined for a Gateway address it cannot use. */
export type OpenSessionCalls = (session: string) => SessionCalls | undefined;
