/**
 * Gateway's bot routes for an app: the person's bots, one bot's chat and runs, its triggers, and the writes that change
 * them. The paths are the ones `crates/nexus-client/src/{bots,bot_sessions,bot_triggers,bot_work}.rs` name for the
 * desktop and the CLI. Each answer reads leniently (`bots.ts`); a refusal throws the core client's `CoreError`.
 */
import {
  BOT_MEMORY_MAX,
  readBot,
  readBotMemory,
  readBotSession,
  readBotSessionDetail,
  readBotSessions,
  readBots,
  readCard,
  readRunPage,
  readTrigger,
  readTriggers,
  type Bot,
  type BotMemoryItem,
  type BotRunPage,
  type BotSession,
  type BotSessionDetail,
  type BotTrigger,
  type BotTriggerRequest,
  type CreateBotRequest,
  type RunCard,
  type UpdateBotRequest,
} from "./bots";
import { CoreError } from "./core-client";
import { newIdempotencyKey } from "./idempotency-key";

/** One typed request with the client's credentials: the core client's `request`. */
export type BotsRequest = (method: string, path: string, body?: unknown, requestId?: string, signal?: AbortSignal) => Promise<unknown>;

/** The most runs one read returns. */
const RUNS_MAX = 100;

export const botsPath = "/v1/bots";
export const botPath = (id: string) => `${botsPath}/${encodeURIComponent(id)}`;
export const botSessionsPath = (id: string) => `${botPath(id)}/sessions`;
export const botSessionPath = (id: string, session: string) => `${botSessionsPath(id)}/${encodeURIComponent(session)}`;
export const botTriggersPath = (id: string) => `${botPath(id)}/triggers`;
export const botTriggerPath = (id: string, trigger: string) => `${botTriggersPath(id)}/${encodeURIComponent(trigger)}`;

/** An answer that should have held a value and did not: Gateway said something this client can't read. */
function unread<T>(value: T | undefined, what: string): T {
  if (value === undefined) throw new CoreError(502, `Nexus answered with no ${what}. Try again.`, "unreadable_answer");
  return value;
}

/**
 * Whether a refusal of `GET /v1/bots` says this Gateway serves no bots: an older one, or one with bots off (404, 405
 * or 501). On a bot's own route a 404 is a missing bot instead, as the CLI reads it.
 */
export function botsUnavailable(error: unknown): boolean {
  return error instanceof CoreError && (error.status === 404 || error.status === 405 || error.status === 501);
}

export function createBotsClient(request: BotsRequest) {
  /** A write with its own key, so a retry after a lost answer does not do it twice. */
  const write = (method: string, path: string, body?: unknown, signal?: AbortSignal) => request(method, path, body, newIdempotencyKey(), signal);

  return {
    /** `GET /v1/bots`: the person's own bots and the organization's company bots, Nexus among them. */
    list: async (signal?: AbortSignal): Promise<Bot[]> => readBots(await request("GET", botsPath, undefined, undefined, signal)),
    /** `GET /v1/bots/{id}`. `nexus` names the person's own Nexus. */
    bot: async (id: string, signal?: AbortSignal): Promise<Bot> => unread(readBot(await request("GET", botPath(id), undefined, undefined, signal)), "bot"),
    /** `POST /v1/bots`. */
    create: async (body: CreateBotRequest): Promise<Bot> => unread(readBot(await write("POST", botsPath, body)), "bot"),
    /** `PATCH /v1/bots/{id}`. */
    update: async (id: string, body: UpdateBotRequest): Promise<Bot> => unread(readBot(await write("PATCH", botPath(id), body)), "bot"),
    /** `DELETE /v1/bots/{id}`. A bot already gone counts as deleted. Nexus can't be deleted (`nexus_bot`). */
    remove: async (id: string): Promise<void> => {
      try {
        await write("DELETE", botPath(id));
      } catch (error) {
        if (!(error instanceof CoreError && error.status === 404)) throw error;
      }
    },
    /** `POST /v1/bots/{id}/pause`. */
    pause: async (id: string): Promise<Bot> => unread(readBot(await write("POST", `${botPath(id)}/pause`)), "bot"),
    /** `POST /v1/bots/{id}/resume`. A pause only the system lifts is refused (409 `bot_system_pause`). */
    resume: async (id: string): Promise<Bot> => unread(readBot(await write("POST", `${botPath(id)}/resume`)), "bot"),
    /** `GET /v1/bots/{id}/runs`: newest first, `limit` of them (1 to 100; Gateway's default is 20), after `before`. */
    runs: async (id: string, query: { limit?: number; before?: string } = {}, signal?: AbortSignal): Promise<BotRunPage> => {
      const params = new URLSearchParams();
      if (query.limit !== undefined) params.set("limit", String(Math.min(Math.max(Math.round(query.limit), 1), RUNS_MAX)));
      if (query.before) params.set("before", query.before);
      const search = params.size ? `?${params}` : "";
      return readRunPage(await request("GET", `${botPath(id)}/runs${search}`, undefined, undefined, signal));
    },
    /** `POST /v1/bots/{id}/runs/{runId}/cancel`: a queued run that has not started. */
    cancelRun: async (id: string, run: string): Promise<void> => {
      await write("POST", `${botPath(id)}/runs/${encodeURIComponent(run)}/cancel`);
    },
    /** `GET /v1/bots/{id}/sessions`: the bot's conversations, newest first. Every bot but Nexus has one. */
    sessions: async (id: string, signal?: AbortSignal): Promise<BotSession[]> =>
      readBotSessions(await request("GET", botSessionsPath(id), undefined, undefined, signal)),
    /** `POST /v1/bots/{id}/sessions`: a bot's one conversation, made on first use; for Nexus, always a new one. */
    openSession: async (id: string): Promise<BotSession> => unread(readBotSession(await write("POST", botSessionsPath(id))), "conversation"),
    /** `GET /v1/bots/{id}/sessions/{sessionId}`: the conversation with its run cards, newest first. */
    session: async (id: string, session: string, signal?: AbortSignal): Promise<BotSessionDetail> =>
      readBotSessionDetail(await request("GET", botSessionPath(id, session), undefined, undefined, signal)),
    /** `POST .../sessions/{sessionId}/messages`: queues a run and answers its card. */
    send: async (id: string, session: string, text: string): Promise<RunCard> =>
      unread(readCard(await write("POST", `${botSessionPath(id, session)}/messages`, { text })), "run"),
    /**
     * `GET /v1/bots/{id}/memory`: what the bot wakes with, its log lines and summaries of older ones. With `q`, the
     * lines that hold every word of it instead. `limit` is 1 to 96 (Gateway's default is 96).
     */
    memory: async (id: string, query: { limit?: number; q?: string } = {}, signal?: AbortSignal): Promise<BotMemoryItem[]> => {
      const params = new URLSearchParams();
      if (query.limit !== undefined) params.set("limit", String(Math.min(Math.max(Math.round(query.limit), 1), BOT_MEMORY_MAX)));
      const q = query.q?.trim();
      if (q) params.set("q", q);
      const search = params.size ? `?${params}` : "";
      return readBotMemory(await request("GET", `${botPath(id)}/memory${search}`, undefined, undefined, signal));
    },
    /** `DELETE /v1/bots/{id}/memory/lines/{seq}`: forgets one log line for good. A line already gone counts as forgotten. */
    forgetLine: async (id: string, seq: number): Promise<void> => {
      try {
        await write("DELETE", `${botPath(id)}/memory/lines/${seq}`);
      } catch (error) {
        if (!(error instanceof CoreError && error.status === 404 && error.code === "entry_not_found")) throw error;
      }
    },
    /** `GET /v1/bots/{id}/triggers`. */
    triggers: async (id: string, signal?: AbortSignal): Promise<BotTrigger[]> =>
      readTriggers(await request("GET", botTriggersPath(id), undefined, undefined, signal)),
    /** `POST /v1/bots/{id}/triggers`. */
    addTrigger: async (id: string, body: BotTriggerRequest): Promise<BotTrigger> =>
      unread(readTrigger(await write("POST", botTriggersPath(id), body)), "trigger"),
    /** `PUT /v1/bots/{id}/triggers/{triggerId}`: replaces the whole trigger (`triggerRequest` keeps what is not changed). */
    saveTrigger: async (id: string, trigger: string, body: BotTriggerRequest): Promise<BotTrigger> =>
      unread(readTrigger(await write("PUT", botTriggerPath(id, trigger), body)), "trigger"),
    /** `DELETE /v1/bots/{id}/triggers/{triggerId}`. */
    removeTrigger: async (id: string, trigger: string): Promise<void> => {
      await write("DELETE", botTriggerPath(id, trigger));
    },
  };
}

export type BotsClient = ReturnType<typeof createBotsClient>;
