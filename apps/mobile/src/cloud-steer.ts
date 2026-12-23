import { newIdempotencyKey, type CoreClient } from "@nexus/kit";
import { openCloudRelay, relayApprove, relayRename, relayReserveSleep, relaySend, relaySendFiles, relayStop, relayTaskOutput, relayTaskStop, relayThreadEvents, type CloudRelay, type RelayApproval, type RelayFile, type RelaySocket, type RelayThreadEvent, type SleepReservation } from "@nexus/kit/cloud-relay";
import { steerRoute, type CloudRow } from "./cloud-sessions";
import type { SessionCommands } from "./core-session";
import type { OpenSessionCalls, SessionCalls } from "./core-session-calls";

type Core = Pick<CoreClient, "sendCloudSessionMessage" | "answerCloudSession" | "stopCloudSession" | "cloudMachine" | "wakeCloudMachine" | "cloudMachineConnect">;
export type SteerTarget = Pick<CloudRow, "sessionId" | "machineId" | "threadId">;

/** How long the phone waits for a woken machine's host: 20 looks, 3 seconds apart. */
export const WAKE_LOOKS = 20;
export const WAKE_EVERY_MS = 3_000;

/**
 * Steers one cloud session from the phone: Send, an approval's answer and Stop (`steerRoute` says which way each
 * goes). The stream to the machine's host opens on the first action and stays open for the next, until `close`. A
 * machine that sleeps is woken first, and the phone waits for its host. While the screen follows the session over the core
 * protocol, `commands` takes what it can first. No React Native, so vitest runs it.
 */
export class CloudSteer {
  /** The session's commands over the core protocol, while its screen follows it that way. */
  commands: SessionCommands | undefined;
  private relay: CloudRelay | undefined;
  private opening: Promise<CloudRelay> | undefined;
  private readonly sessions = new Map<string, SessionCalls>();
  private closed = false;
  /** A message's key, kept while it may not have reached Gateway, so a retry of the same text is the same message. */
  private sendKey: { text: string; key: string } | undefined;

  constructor(
    private readonly core: Core,
    private readonly open: (url: string, headers: Record<string, string>) => RelaySocket,
    private readonly wait: (ms: number) => Promise<void> = (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
    private readonly openCalls?: OpenSessionCalls,
  ) {}

  async send(target: SteerTarget, text: string, queued: boolean, files: readonly RelayFile[] = []): Promise<void> {
    if (steerRoute("send", target, files.length > 0) === "gateway") {
      if (this.sendKey?.text !== text) this.sendKey = { text, key: newIdempotencyKey() };
      if (!await this.commands?.send(text, this.sendKey.key)) await this.core.sendCloudSessionMessage(target.sessionId!, { text }, this.sendKey.key);
      this.sendKey = undefined;
      return;
    }
    if (files.length) await this.sendFiles(target, text, files, queued);
    else await relaySend(await this.host(target), thread(target), text, queued);
  }

  async sendFiles(target: SteerTarget, text: string, files: readonly RelayFile[], queued: boolean): Promise<void> {
    await relaySendFiles(await this.host(target), thread(target), text, files, queued);
  }

  async approve(target: SteerTarget, approval: RelayApproval): Promise<void> {
    if (target.sessionId && !approval.answers && await this.commands?.answer(approval.requestId, approval.decision, approval.message)) return;
    if (steerRoute("approve", target, approval) === "gateway") {
      const decision = approval.decision === "deny" ? "deny" : "allow";
      await this.core.answerCloudSession(target.sessionId!, { requestId: approval.requestId, decision, message: approval.message });
      return;
    }
    await relayApprove(await this.host(target), thread(target), approval);
  }

  /** Stop interrupts the current turn: over the core protocol, else through the host. The next message continues the session. */
  async stop(target: SteerTarget): Promise<"interrupted" | "unreachable"> {
    if (target.sessionId && await this.commands?.interrupt()) return "interrupted";
    let relay: CloudRelay;
    try {
      relay = await this.host(target);
    } catch (error) {
      if (!target.sessionId) throw error;
      return "unreachable";
    }
    await relayStop(relay, thread(target));
    return "interrupted";
  }

  /** Rename: Gateway keeps the new title and tells the machine, which can sleep on. Otherwise through the host. */
  async rename(target: SteerTarget, title: string): Promise<void> {
    if (await this.calls(target)?.change("updateSession", { title })) return;
    await relayRename(await this.host(target), thread(target), title);
  }

  /** End a session Gateway started after the person confirms. */
  async end(sessionId: string): Promise<"ended"> {
    await this.core.stopCloudSession(sessionId, newIdempotencyKey());
    return "ended";
  }

  /** The session's events after `afterSeq`. Gateway keeps the machine's log with the same numbers, so either can go on from the other. */
  async taskEvents(target: SteerTarget, afterSeq: number): Promise<RelayThreadEvent[]> {
    const calls = await this.agentWork(target);
    const stored = calls && await storedEvents(calls, thread(target), afterSeq);
    if (stored) return stored;
    return relayThreadEvents(await this.host(target), { threadId: thread(target), afterSeq });
  }

  async taskOutput(target: SteerTarget, taskId: string) {
    const output = await (await this.agentWork(target))?.read("readTaskOutput", { task: taskId });
    if (output) return output;
    return relayTaskOutput(await this.host(target), { threadId: thread(target), taskId });
  }

  async stopTask(target: SteerTarget, taskId: string): Promise<void> {
    if (await (await this.agentWork(target))?.change("changeTask", { change: { kind: "stop", task: taskId } })) return;
    await relayTaskStop(await this.host(target), { threadId: thread(target), taskId });
  }

  /** Runs a call on the session's host, waiting for it to wake when needed. */
  async runOnMachine<T>(
    target: SteerTarget,
    run: (relay: CloudRelay, threadId: string) => Promise<T>,
    onWake?: () => void,
  ): Promise<T> {
    const threadId = thread(target);
    return run(await this.host(target, onWake), threadId);
  }

  /**
   * Reserves machine `machineId` for a sleep through its host (`relayReserveSleep`). It never wakes the machine. A host
   * the phone cannot reach now holds no turn it could cut, so the sleep goes ahead unchecked.
   */
  async reserveSleep(machineId: string): Promise<SleepReservation> {
    let relay: CloudRelay;
    try {
      relay = this.relay?.open() ? this.relay : await this.dial(machineId);
    } catch {
      return { kind: "unchecked" };
    }
    return relayReserveSleep(relay);
  }

  /** The session's calls over the core protocol. Undefined: Gateway does not have the session, or not this way. */
  calls({ sessionId }: SteerTarget): SessionCalls | undefined {
    if (!sessionId || this.closed) return undefined;
    const calls = this.sessions.get(sessionId) ?? this.openCalls?.(sessionId);
    if (calls) this.sessions.set(sessionId, calls);
    return calls;
  }

  /** The session's calls, on a Gateway that offers the work of its agent. */
  private async agentWork(target: SteerTarget): Promise<SessionCalls | undefined> {
    const calls = this.calls(target);
    return await calls?.offers("agentWork") ? calls : undefined;
  }

  /** Closes the streams; the next action opens them again. */
  close(): void {
    for (const calls of this.sessions.values()) calls.close();
    this.sessions.clear();
    this.relay?.close();
    this.relay = undefined;
  }

  /** The screen went: close the stream, and stop waiting for a machine to wake. */
  dispose(): void {
    this.closed = true;
    this.close();
  }

  /** Opens the session's host stream, waking its machine when it sleeps. */
  host(target: SteerTarget, onWake?: () => void): Promise<CloudRelay> {
    if (this.closed) return Promise.reject(new Error("The session's screen closed."));
    if (this.relay?.open()) return Promise.resolve(this.relay);
    this.opening ??= this.connect(target, onWake).finally(() => { this.opening = undefined; });
    return this.opening;
  }

  private async connect(target: SteerTarget, onWake?: () => void): Promise<CloudRelay> {
    const machineId = target.machineId;
    if (!machineId || !target.threadId) throw new Error("This session's machine isn't ready yet. Try again in a moment.");
    try {
      return await this.dial(machineId);
    } catch (first) {
      if (this.closed) throw first;
      const machine = await this.core.cloudMachine(machineId);
      if (this.closed || machine.hostOnline) throw first;
      if (machine.state === "failed" || machine.state === "gone") throw new Error("This session's machine is gone.");
      onWake?.();
      if (machine.state === "sleeping" || machine.state === "stopping") await this.core.wakeCloudMachine(machineId, newIdempotencyKey());
      for (let look = 0; look < WAKE_LOOKS && !this.closed; look++) {
        await this.wait(WAKE_EVERY_MS);
        if (this.closed) break;
        const now = await this.core.cloudMachine(machineId);
        if (this.closed) break;
        if (now.hostOnline) return this.dial(machineId);
        if (now.state === "failed" || now.state === "gone") throw new Error("This session's machine is gone.");
      }
      throw new Error("The session's machine didn't wake in time. Try again.");
    }
  }

  private async dial(machineId: string): Promise<CloudRelay> {
    const relay: CloudRelay = await openCloudRelay(this.core.cloudMachineConnect(machineId, this.open), {
      onClose: () => { if (this.relay === relay) this.relay = undefined; },
    });
    if (this.closed) {
      relay.close();
      throw new Error("The session's screen closed.");
    }
    this.relay = relay;
    return relay;
  }
}

const thread = (target: SteerTarget) => {
  if (!target.threadId) throw new Error("This session's machine isn't ready yet. Try again in a moment.");
  return target.threadId;
};

/** Every event that Gateway has after `after`, page by page. Undefined: Gateway did not answer one of them. */
async function storedEvents(calls: SessionCalls, threadId: string, after: number): Promise<RelayThreadEvent[] | undefined> {
  const all: RelayThreadEvent[] = [];
  for (let last = after; ;) {
    const page = await calls.read("listSessionEvents", { after: last });
    if (!page) return undefined;
    for (const { seq, at, event } of page.events) all.push({ threadId, seq, at: Date.parse(at), event });
    const next = page.events.at(-1)?.seq ?? page.head;
    if (next >= page.head || next <= last) return all;
    last = next;
  }
}
