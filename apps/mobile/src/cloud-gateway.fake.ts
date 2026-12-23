import type { Transport } from "@nexus/kit/protocol/client";
import { vi } from "vitest";
import { CloudSteer } from "./cloud-steer";
import { SessionCalls } from "./core-session-calls";

export type Answer = { ok: unknown } | { error: { type: string; code: string; message: string; nexus?: unknown } };
export type Sent = { call: string; args: Record<string, unknown> };

const LIMITS = { frameBytes: 1_048_576, pingAfterMs: 30_000, closeAfterMs: 60_000, reconnectMinMs: 1_000, reconnectMaxMs: 30_000 };
export const refusal = (code: string, message = "No.", nexus?: unknown): Answer => ({ error: { type: "invalid_request_error", code, message, nexus } });

/** A Gateway that answers each call as `answer` says, and counts the streams to the session's machine. */
export function phone(answer: (sent: Sent) => Answer, { features = ["sessions", "fullWorkspace"], open = true } = {}) {
  const sent: Sent[] = [];
  let closed = 0;
  const transport: Transport = {
    open(app) {
      queueMicrotask(() => open ? app.open() : app.closed());
      return {
        send(text) {
          const { hello, id, call, args } = JSON.parse(text) as Sent & { hello?: unknown; id: number };
          const reply = (value: unknown) => queueMicrotask(() => app.text(JSON.stringify(value)));
          if (hello) return reply({ hello: { protocol: 2, server: { kind: "gateway", version: "1", connection: "c" }, features, limits: LIMITS } });
          sent.push({ call, args });
          reply({ id, ...answer({ call, args }) });
        },
        close() { closed++; },
      };
    },
  };
  const connect = vi.fn(() => { throw new Error(TO_MACHINE); });
  const machine = vi.fn(async () => ({ id: "cm_1", hostOnline: true, state: "ready" }) as never);
  const never = vi.fn() as never;
  const core = {
    sendCloudSessionMessage: never, answerCloudSession: never, stopCloudSession: never, wakeCloudMachine: never,
    cloudMachine: machine, cloudMachineConnect: connect,
  };
  const steer = new CloudSteer(core as never, never, async () => undefined, (session) => new SessionCalls(session, { transport, token: "t", version: "1" }));
  return { steer, sent, connect, closed: () => closed };
}

/** A cloud session that Gateway started. */
export const target = { sessionId: "cs_1", machineId: "cm_1", threadId: "t_1" };
/** What a call says that went to the session's machine. */
export const TO_MACHINE = "To the machine.";
