// Plays a conformance scenario through the real client, as crates/nexus-protocol-client/tests/support does.
//
// A scenario speaks in frames, and an app speaks in calls and subscriptions. ClientTarget stands between them. It does
// each frame the scenario sends through the client's API, and writes what the API gives back as the frames the scenario
// expects. The client's own frame goes to the fake server only when the scenario sends the same one. So a scenario also
// checks each frame the client writes, and each `after` it resumes from.
import { isDeepStrictEqual } from "node:util";
import { CallError, Client, type Watch, type WatchItem } from "../client";
import type { Json, JsonObject, Received, Setup, Target } from "../conformance";
import { FakeServer } from "../fake-server";
import type { UiRequest, WatchAgentsArgs, WatchSessionChangesArgs } from "../types";
import { FakeClock, type Side, type Wire } from "./wires";

/** What each subscription gives, with a push as its name and its payload. */
type Item = WatchItem<{ event: string; payload: unknown }>;

/** The lists: the client gives their pushes without the name. */
const LISTS = {
  watchAccount: "accountChanged",
  watchAgents: "agentsChanged",
  watchEngineUpdate: "engineUpdateChanged",
  watchMachines: "machinesChanged",
  watchProjects: "projectsChanged",
  watchSchedules: "schedulesChanged",
  watchSessionChanges: "sessionChanges",
  watchSessions: "sessionsChanged",
  watchSharedMemory: "sharedMemoryChanged",
  watchTerminals: "terminalsChanged",
};

interface Subscription {
  /** The `watch…` call and its arguments, without the place it starts from. */
  follows: [string, JsonObject];
  /** The id of the scenario's `watch…` call. */
  id: Json;
  /** The number the scenario knows it by. A new one each time it starts. */
  sub: number;
  started: boolean;
  /** The client watches again by itself, and the scenario did not ask for that yet: what it gives waits here. */
  ahead?: Item[];
  watch?: Watch;
}

export class ClientTarget implements Target {
  readonly #server = new FakeServer();
  readonly #wire: Wire;
  #client?: Client;
  #side?: Side;
  #refusal?: JsonObject;
  #received: Received[] = [];
  #subscriptions = new Set<Subscription>();
  #subs = 0;

  constructor(wire: Wire) {
    this.#wire = wire;
  }

  setup(setup: Setup): void {
    this.#server.setup(setup);
  }

  connect(): void {
    this.stop();
    this.#received = [];
    this.#server.connect();
  }

  stop(): void {
    this.#client?.close();
    this.#client = this.#side = this.#refusal = undefined;
    this.#subscriptions.clear();
  }

  async send(frame: JsonObject): Promise<void> {
    if (frame.hello) return this.#hello(frame.hello as JsonObject);
    const { id = null, call, args = {} } = frame as { id?: Json; call: string; args?: JsonObject };
    const client = this.#client;
    if (!client) throw new Error("a hello comes first");
    let same = (sent: JsonObject) => isDeepStrictEqual(sent.args, args);
    if (call.startsWith("watch")) this.#watch(client, id, call, args);
    else if (call === "unwatch") {
      const subscription = [...this.#subscriptions].find(({ sub }) => sub === args.sub);
      subscription?.watch?.end();
      this.#frame({ id, ok: {} });
      // The server's own number, which the client keeps to itself.
      same = () => true;
    } else {
      client.request(call, args).then(
        (ok) => this.#frame({ id, ok: ok as JsonObject }),
        (error: CallError) => this.#frame(error.error ? { id, error: error.error as Json } : { id, clientError: error.message }),
      );
    }
    await this.#wire.settle();
    this.#server.send(this.#take(`${call} with ${JSON.stringify(args)}`, (sent) => sent.call === call && same(sent)));
  }

  async receive(): Promise<Received> {
    for (;;) {
      const next = this.#received.shift();
      if (next) return next;
      const got = this.#server.receive();
      if ("quiet" in got || !this.#client || !this.#side) return got;
      if ("frame" in got) {
        if (!this.#client.hello()) this.#refusal = got.frame;
        this.#side.send(got.frame);
        await this.#wire.settle();
        continue;
      }
      this.#side.end(got.closed);
      await this.#wire.settle();
      await this.#refuseAgain(got.closed);
      if (this.#client.status().kind === "up") throw new Error("the client did not see the close");
      this.#received.push(got);
    }
  }

  advance(ms: number): void {
    this.#server.advance(ms);
  }

  emit(emit: JsonObject): void {
    this.#server.emit(emit);
  }

  emitDelta(delta: JsonObject): void {
    this.#server.emitDelta(delta);
  }

  pause(): void {
    this.#server.pause();
  }

  resume(): void {
    this.#server.resume();
  }

  async #hello(hello: JsonObject): Promise<void> {
    const tokens = typeof hello.token === "string" ? hello.token : "";
    const give = (request: UiRequest) => this.#frame({ event: "uiRequest", payload: request as unknown as Json });
    const screenWork = Object.fromEntries((hello.features as string[] | undefined ?? []).map((feature) => [feature, give]));
    const config = { client: { name: "conformance", version: "1" }, tokens, screenWork };
    // The clock stands still: a scenario moves only the server's.
    const client = new Client(config, this.#wire.transport, new FakeClock());
    this.#client = client;
    client.statusChanges((status) => {
      if (status.kind === "up") this.#frame({ hello: client.hello() as unknown as Json });
      if (status.kind === "stopped" && status.error) this.#frame({ error: status.error as Json });
    });
    await this.#wire.settle();
    this.#side = this.#wire.sides.at(-1);
    const sent = this.#take("a hello", (frame) => "hello" in frame);
    // The client speaks one version. The scenario that asks for another is about the server's answer.
    this.#server.send({ hello: { ...(sent.hello as JsonObject), protocol: hello.protocol ?? null } });
  }

  /**
   * A client whose token was refused asks for a fresh one and tries once more before it tells the app. The scenario
   * says hello once, so its answer serves both.
   */
  async #refuseAgain(code: number): Promise<void> {
    const side = this.#wire.sides.at(-1);
    if (!this.#refusal || !side || side === this.#side) return;
    side.send(this.#refusal);
    side.end(code);
    this.#refusal = undefined;
    await this.#wire.settle();
  }

  #watch(client: Client, id: Json, call: string, args: JsonObject): void {
    const { after = 0, ...rest } = args;
    const follows: Subscription["follows"] = [call, rest];
    const again = [...this.#subscriptions].find((one) => one.ahead && isDeepStrictEqual(one.follows, follows));
    if (again) {
      const items = again.ahead ?? [];
      again.ahead = undefined;
      again.started = false;
      again.id = id;
      for (const item of items) this.#item(again, item);
      return;
    }
    const subscription: Subscription = { follows, id, sub: 0, started: false };
    this.#subscriptions.add(subscription);
    const take = (item: Item) => this.#item(subscription, item);
    /** A list's item, with the name of its push. */
    const named = (event: string) => (item: WatchItem<unknown>) =>
      take(item.kind === "push" ? { kind: "push", push: { event, payload: item.push } } : item);
    switch (call) {
      case "watchSession":
        subscription.watch = client.watchSession(String(args.session), Number(after), take);
        return;
      case "watchTerminal":
        subscription.watch = client.watchTerminal(String(args.session), String(args.terminal), Number(after), take);
        return;
      case "watchSessionChanges":
        subscription.watch = client.watchSessionChanges(args as WatchSessionChangesArgs, named(LISTS[call]));
        return;
      case "watchSessions":
        subscription.watch = client.watchSessions(args, named(LISTS[call]));
        return;
      case "watchAccount":
        subscription.watch = client.watchAccount(named(LISTS[call]));
        return;
      case "watchMachines":
        subscription.watch = client.watchMachines(named(LISTS[call]));
        return;
      case "watchProjects":
        subscription.watch = client.watchProjects(named(LISTS[call]));
        return;
      case "watchTerminals":
        subscription.watch = client.watchTerminals(String(args.session), named(LISTS[call]));
        return;
      case "watchPullRequests":
        subscription.watch = client.watchPullRequests(take);
        return;
      case "watchSchedules":
        subscription.watch = client.watchSchedules(named(LISTS[call]));
        return;
      case "watchAgents":
        subscription.watch = client.watchAgents(args as WatchAgentsArgs, named(LISTS[call]));
        return;
      case "watchEngineUpdate":
        subscription.watch = client.watchEngineUpdate(named(LISTS[call]));
        return;
      case "watchSharedMemory":
        subscription.watch = client.watchSharedMemory(named(LISTS[call]));
        return;
      default:
        throw new Error(`the client has no ${call}`);
    }
  }

  /** Writes what a subscription gave as the frame it came from. */
  #item(subscription: Subscription, item: Item): void {
    if (subscription.ahead) {
      subscription.ahead.push(item);
      return;
    }
    const { id } = subscription;
    switch (item.kind) {
      case "started":
        subscription.sub = ++this.#subs;
        subscription.started = true;
        return this.#frame({ id, ok: { sub: subscription.sub, head: item.head } });
      case "push":
        if (item.push.event === "lagged") subscription.ahead = [];
        return this.#frame({ event: item.push.event, sub: subscription.sub, payload: item.push.payload as Json });
      case "restarted":
        subscription.ahead = [];
        return this.#frame({ id, error: item.error as Json });
      case "ended": {
        const error = item.error as Json;
        if (!subscription.started) return this.#frame({ id, error });
        return this.#frame({ event: "subscriptionEnded", sub: subscription.sub, payload: { error } });
      }
    }
  }

  #frame(frame: JsonObject): void {
    this.#received.push({ frame });
  }

  /** The client's frame that `matches`, which the scenario sends now. */
  #take(what: string, matches: (frame: JsonObject) => boolean): JsonObject {
    const frames = this.#side?.frames ?? [];
    const [frame] = frames.splice(frames.findIndex(matches), frames.some(matches) ? 1 : 0);
    if (!frame) throw new Error(`the client did not send ${what}: ${JSON.stringify(frames)}`);
    return frame;
  }
}
