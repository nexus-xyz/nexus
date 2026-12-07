/**
 * The phone's device links (device link v1, `@nexus/kit/link/device-link`): at most one live link per computer, open
 * while a computer screen or session uses it and the app is in the foreground.
 *
 * Opening races the direct address that last worked for that computer against Gateway's relay; the first handshake
 * wins and the other closes. On the relay, the computer's `hello` names its direct addresses: the phone tries each for
 * 2 s and moves to the first that answers, closing the relay once nothing waits on it. A link that drops opens again
 * (direct and relay raced again) with backoff; the app going to the background closes every link.
 *
 * Callers never hold a link: they ask this for requests, commands and watches by computer. A watch outlives a link: it
 * is sent again on the next one, after the last event it delivered, so the computer sends the gap.
 *
 * Pure TypeScript with no React Native import, so vitest runs it. `use-computer-links.ts` gives it the platform.
 */
import { type DeviceLink, LinkError, type LinkPeer, type LinkSocket, openDeviceLink, type OpenLinkOptions, type WatchListener } from "@nexus/kit/link/device-link";
import { linkConnectHeaders } from "@nexus/kit/link/gateway-leg";
import type { CommandState, LinkScope } from "@nexus/kit/link/protocol";

export type LinkStatus = "idle" | "connecting" | "live" | "offline";

/** What the phone needs to open a link to one computer: who it is, how it signs, and the computer it verified. */
export interface LinkPeerInfo {
  scope: LinkScope;
  deviceId: string;
  /** Ed25519 over bytes (the link's `auth`) and over text (Gateway's proof). */
  sign: (message: Uint8Array) => Promise<Uint8Array>;
  signText: (message: string) => Promise<Uint8Array>;
  computer: LinkPeer;
}

export interface ComputerLinksDeps {
  /** The account and the computer's verified runner; `undefined` when it is not a destination for this phone. */
  peer(computerId: string): Promise<LinkPeerInfo | undefined>;
  /** Gateway's relay leg with the proof headers (`CoreClient.computerLinkConnect`). */
  relay(computerId: string, proof: Record<string, string>): LinkSocket;
  /** A direct WebSocket to a computer's private address. */
  dial(url: string): LinkSocket;
  /** The direct address that last worked, per computer (not a secret: a private network address). */
  remembered: { get(computerId: string): string | undefined; set(computerId: string, url: string): void };
  /** Gateway's clock now, for the proof's `issuedAt`. */
  gatewayNow(): number;
  verify: OpenLinkOptions["verify"];
  /** Whether direct addresses may be dialled (`ws://` on a private network). Off: the relay only. On by default. */
  direct?: boolean;
  /** Tests: the link opener and timers. */
  open?: typeof openDeviceLink;
}

/** Waits between attempts after a failure, then the last one repeats. */
export const LINK_BACKOFF_MS = [1000, 2000, 5000, 10_000, 30_000, 60_000];
/** How long a direct address may take to answer while on the relay. */
export const DIRECT_TRY_MS = 2000;
/** A link nobody uses closes after this, so moving between screens does not reopen it. */
export const LINK_LINGER_MS = 30_000;
/** How long a request waits for a listed computer's link to open before saying it can't be reached. */
export const LINK_READY_MS = 8000;
/** A link that lasted this long counts as working: when it drops, the next opens at once and backoff starts over. */
const STABLE_MS = 60_000;
/** How long a replaced relay link may finish what waits on it. */
const DRAIN_MS = 30_000;

type WatchEntry = { threadId: string; after: number; listener: WatchListener; detach?: () => void };

class Slot {
  status: LinkStatus = "idle";
  link?: DeviceLink;
  via?: "direct" | "relay";
  users = 0;
  failures = 0;
  /** When the current link went live. */
  since = 0;
  /** Bumped to cancel an attempt in flight. */
  generation = 0;
  timer?: ReturnType<typeof setTimeout>;
  linger?: ReturnType<typeof setTimeout>;
  readonly watches = new Set<WatchEntry>();
  readonly listeners = new Set<() => void>();
  constructor(readonly computerId: string) {}
}

export class ComputerLinks {
  private readonly slots = new Map<string, Slot>();
  private foreground = true;
  private connected = new Set<string>();
  private readonly listeners = new Set<() => void>();
  private closed = false;

  constructor(private readonly deps: ComputerLinksDeps) {}

  private slot(computerId: string): Slot {
    let slot = this.slots.get(computerId);
    if (!slot) {
      slot = new Slot(computerId);
      this.slots.set(computerId, slot);
    }
    return slot;
  }

  /** Keeps a link to `computerId` open (or opening) until the returned release. */
  acquire(computerId: string): () => void {
    const slot = this.slot(computerId);
    slot.users++;
    clearTimeout(slot.linger);
    slot.linger = undefined;
    if (slot.status === "idle" || (slot.status === "offline" && slot.timer === undefined)) this.connect(slot);
    let released = false;
    return () => {
      if (released) return;
      released = true;
      slot.users--;
      if (slot.users > 0) return;
      slot.linger = setTimeout(() => {
        slot.linger = undefined;
        if (slot.users === 0) this.stop(slot, "idle");
      }, LINK_LINGER_MS);
    };
  }

  status(computerId: string): LinkStatus {
    return this.slots.get(computerId)?.status ?? "idle";
  }

  /** Whether a link is live now. */
  live(computerId: string): boolean {
    return this.status(computerId) === "live";
  }

  /**
   * Online for the phone: a live link, or Gateway lists a live host connection for it and this phone's last attempt
   * to open a link did not fail. A listed computer this phone cannot reach is not online here.
   */
  online(computerId: string): boolean {
    return this.live(computerId) || (this.connected.has(computerId) && this.status(computerId) !== "offline");
  }

  /** Gateway lists a live host connection for the computer (`GET /v1/computers/connected`). */
  listed(computerId: string): boolean {
    return this.connected.has(computerId);
  }

  /**
   * Waits up to `timeoutMs` for a live link to the computer, opening one (or trying again now) if needed. `true` once
   * live; `false` when an attempt failed or the time ran out.
   */
  async ready(computerId: string, timeoutMs = LINK_READY_MS): Promise<boolean> {
    if (this.live(computerId)) return true;
    const slot = this.slot(computerId);
    const release = this.acquire(computerId);
    try {
      if (slot.status === "offline") {
        slot.failures = 0;
        this.connect(slot);
      }
      return await new Promise<boolean>((resolve) => {
        const done = (value: boolean) => {
          clearTimeout(timer);
          stop();
          resolve(value);
        };
        const timer = setTimeout(() => done(false), timeoutMs);
        const stop = this.subscribe(computerId, () => {
          const status = this.status(computerId);
          if (status === "live") done(true);
          else if (status === "offline" || status === "idle") done(false);
        });
        if (this.live(computerId)) done(true);
      });
    } finally {
      release();
    }
  }

  /** The computer's `hello`, while a link is live. */
  hello(computerId: string) {
    const slot = this.slots.get(computerId);
    return slot?.status === "live" ? slot.link?.hello : undefined;
  }

  /** Hears every change of one computer's status. */
  subscribe(computerId: string, listener: () => void): () => void {
    const slot = this.slot(computerId);
    slot.listeners.add(listener);
    return () => slot.listeners.delete(listener);
  }

  /** Hears every change of any computer's status, and of the connected list. */
  subscribeAll(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  /** `GET /v1/computers/connected`'s answer: a used computer that waits to retry and is now listed tries at once. */
  noteConnected(computerIds: Iterable<string>) {
    this.connected = new Set(computerIds);
    for (const slot of this.slots.values()) {
      if (slot.users > 0 && slot.status === "offline" && this.connected.has(slot.computerId)) {
        clearTimeout(slot.timer);
        slot.timer = undefined;
        this.connect(slot);
      }
    }
    for (const listener of this.listeners) listener();
  }

  /** The app came to the foreground (open what is used) or went to the background (close every link). */
  setForeground(active: boolean) {
    if (this.foreground === active) return;
    this.foreground = active;
    for (const slot of this.slots.values()) {
      if (!active) this.stop(slot, "idle");
      else if (slot.users > 0) {
        slot.failures = 0;
        this.connect(slot);
      }
    }
  }

  /** Sign-out or another organization: every link closes for good. */
  close() {
    this.closed = true;
    for (const slot of this.slots.values()) this.stop(slot, "idle");
    this.slots.clear();
  }

  /**
   * A trust change on this phone: every link closes, and those in use open again, each only after its computer is
   * verified anew (a removed computer is not).
   */
  reset() {
    if (this.closed) return;
    for (const slot of this.slots.values()) {
      this.stop(slot, "idle");
      if (slot.users > 0) {
        slot.failures = 0;
        this.connect(slot);
      }
    }
  }

  /** A computer request over the live link. Rejects with `LinkError` `closed` when there is none. */
  request(computerId: string, request: object, options?: { id?: string; timeoutMs?: number }): Promise<unknown> {
    const link = this.liveLink(computerId);
    return link ? link.request(request, options) : Promise.reject(new LinkError("closed"));
  }

  /**
   * A code command over the live link. `sent`: the command's frame went out, so it may run even if no result comes
   * back; with no live link nothing was sent.
   */
  command(computerId: string, input: { id?: string; threadId: string; action: object }, onState?: (state: CommandState, reason?: string) => void) {
    const link = this.liveLink(computerId);
    if (!link) return { id: input.id ?? "", sent: false, done: Promise.reject(new LinkError("closed")) as Promise<{ state: "completed" | "rejected"; reason?: string }> };
    return link.command(input, onState);
  }

  /**
   * Follows a session on this computer for as long as it is watched: on the live link now, and again on each new link
   * after the last event delivered. Returns the unwatch.
   */
  watch(computerId: string, threadId: string, after: number, listener: WatchListener): () => void {
    const slot = this.slot(computerId);
    const entry: WatchEntry = { threadId, after, listener };
    slot.watches.add(entry);
    if (slot.status === "live" && slot.link) {
      this.attach(slot.link, entry);
      // Watchers of this thread that a watch error left behind (one with no error handling of its own, such as the
      // control state's) ride along on the new watch.
      for (const other of slot.watches) if (other !== entry && other.threadId === threadId && !other.detach) this.attach(slot.link, other);
    }
    return () => {
      slot.watches.delete(entry);
      entry.detach?.();
      entry.detach = undefined;
    };
  }

  /** The last control state of a watched session, while the link is live. */
  control(computerId: string, threadId: string) {
    return this.liveLink(computerId)?.control(threadId);
  }

  private liveLink(computerId: string): DeviceLink | undefined {
    const slot = this.slots.get(computerId);
    return slot?.status === "live" && slot.link?.open ? slot.link : undefined;
  }

  private attach(link: DeviceLink, entry: WatchEntry) {
    entry.detach?.();
    entry.detach = link.watch(entry.threadId, entry.after, {
      ...entry.listener,
      events: (events) => {
        for (const event of events) if (event.seq > entry.after) entry.after = event.seq;
        entry.listener.events?.(events);
      },
      error: (code, message) => {
        // The computer ended the watch on this link.
        entry.detach = undefined;
        entry.listener.error?.(code, message);
      },
    });
  }

  private setStatus(slot: Slot, status: LinkStatus) {
    if (slot.status === status) return;
    slot.status = status;
    for (const listener of slot.listeners) listener();
    for (const listener of this.listeners) listener();
  }

  /** Closes the slot's link and stops trying. */
  private stop(slot: Slot, status: LinkStatus) {
    slot.generation++;
    clearTimeout(slot.timer);
    slot.timer = undefined;
    const link = slot.link;
    slot.link = undefined;
    slot.via = undefined;
    for (const entry of slot.watches) entry.detach = undefined;
    link?.close();
    this.setStatus(slot, status);
  }

  private retry(slot: Slot) {
    if (this.closed || !this.foreground || slot.users === 0) return this.setStatus(slot, slot.users === 0 ? "idle" : "offline");
    const delay = LINK_BACKOFF_MS[Math.min(slot.failures, LINK_BACKOFF_MS.length - 1)]!;
    slot.failures++;
    clearTimeout(slot.timer);
    slot.timer = setTimeout(() => {
      slot.timer = undefined;
      this.connect(slot);
    }, delay);
  }

  private connect(slot: Slot) {
    if (this.closed || !this.foreground) return;
    clearTimeout(slot.timer);
    slot.timer = undefined;
    const generation = ++slot.generation;
    this.setStatus(slot, "connecting");
    void this.attempt(slot, generation).then((opened) => {
      if (generation !== slot.generation) {
        if (opened && opened !== "not-destination") opened.link.close();
        return;
      }
      if (opened === "not-destination") {
        // Not a computer this phone can link to (not verified, or not one of its devices): no point trying again
        // until something changes (a screen opens it anew, the foreground, Gateway's list, a trust change).
        this.setStatus(slot, "offline");
        return;
      }
      if (!opened) {
        this.setStatus(slot, "offline");
        this.retry(slot);
        return;
      }
      this.adopt(slot, opened.link, opened.via, opened.url);
    });
  }

  /** Direct (the remembered address) and relay at once; the first handshake wins, any later one closes. */
  private async attempt(slot: Slot, generation: number): Promise<{ link: DeviceLink; via: "direct" | "relay"; url?: string } | "not-destination" | undefined> {
    let peer: LinkPeerInfo | undefined;
    try {
      peer = await this.deps.peer(slot.computerId);
    } catch {
      // Gateway did not answer: try again later.
      return undefined;
    }
    if (!peer) return "not-destination";
    if (generation !== slot.generation) return undefined;
    const tries: Promise<{ link: DeviceLink; via: "direct" | "relay"; url?: string }>[] = [];
    const url = this.deps.direct === false ? undefined : this.deps.remembered.get(slot.computerId);
    if (url) tries.push(this.open(slot, peer, () => this.deps.dial(url)).then((link) => ({ link, via: "direct" as const, url })));
    tries.push((async () => {
      const proof = await linkConnectHeaders({ gatewayOrigin: peer.scope.gatewayOrigin, computerId: slot.computerId, deviceId: peer.deviceId, now: this.deps.gatewayNow(), sign: peer.signText });
      const link = await this.open(slot, peer, () => this.deps.relay(slot.computerId, proof));
      return { link, via: "relay" as const };
    })());
    return first(tries);
  }

  private open(slot: Slot, peer: LinkPeerInfo, socket: () => LinkSocket, handshakeMs?: number): Promise<DeviceLink> {
    let opened: DeviceLink | undefined;
    const open = this.deps.open ?? openDeviceLink;
    return Promise.resolve().then(() => open({
      socket: socket(),
      scope: peer.scope,
      phone: { deviceId: peer.deviceId, sign: peer.sign },
      computer: peer.computer,
      verify: this.deps.verify,
      ...(handshakeMs ? { handshakeMs } : {}),
      onClose: () => { if (opened && slot.link === opened) this.lost(slot); },
    })).then((link) => {
      opened = link;
      return link;
    });
  }

  private adopt(slot: Slot, link: DeviceLink, via: "direct" | "relay", url?: string) {
    slot.link = link;
    slot.via = via;
    slot.since = Date.now();
    if (via === "direct" && url) this.deps.remembered.set(slot.computerId, url);
    for (const entry of slot.watches) this.attach(link, entry);
    this.setStatus(slot, "live");
    if (via === "relay" && link.hello.direct.length && this.deps.direct !== false) void this.upgrade(slot, link);
  }

  /** On the relay: the first direct address that answers within {@link DIRECT_TRY_MS} takes over. */
  private async upgrade(slot: Slot, relayed: DeviceLink) {
    const generation = slot.generation;
    let peer: LinkPeerInfo | undefined;
    try {
      peer = await this.deps.peer(slot.computerId);
    } catch {
      return;
    }
    if (!peer || generation !== slot.generation) return;
    const tries = relayed.hello.direct.slice(0, 4).map((url) => this.open(slot, peer, () => this.deps.dial(url), DIRECT_TRY_MS).then((link) => ({ link, url })));
    const won = await first(tries);
    if (!won) return;
    if (generation !== slot.generation || slot.link !== relayed || !relayed.open) {
      won.link.close();
      return;
    }
    slot.link = won.link;
    slot.via = "direct";
    this.deps.remembered.set(slot.computerId, won.url);
    for (const entry of slot.watches) this.attach(won.link, entry);
    // The relay finishes what waits on it, then closes.
    void Promise.race([relayed.idle(), new Promise((resolve) => setTimeout(resolve, DRAIN_MS))]).then(() => relayed.close());
  }

  /** The live link dropped: watches wait for the next link, which opens at once and then with backoff. */
  private lost(slot: Slot) {
    slot.link = undefined;
    slot.via = undefined;
    for (const entry of slot.watches) entry.detach = undefined;
    if (this.closed || !this.foreground || slot.users === 0) return this.setStatus(slot, "idle");
    // A link that lasted opens again at once; one that keeps dropping waits longer each time.
    if (Date.now() - slot.since >= STABLE_MS) {
      slot.failures = 0;
      this.connect(slot);
      return;
    }
    this.setStatus(slot, "connecting");
    this.retry(slot);
  }
}

/** The first promise to fulfil; `undefined` when all reject. Later ones that fulfil are closed. */
async function first<T extends { link: DeviceLink }>(tries: Promise<T>[]): Promise<T | undefined> {
  if (!tries.length) return undefined;
  return new Promise((resolve) => {
    let pending = tries.length;
    let won = false;
    for (const attempt of tries) {
      attempt.then(
        (value) => {
          if (won) value.link.close();
          else {
            won = true;
            resolve(value);
          }
        },
        () => {
          if (--pending === 0 && !won) resolve(undefined);
        },
      );
    }
  });
}
