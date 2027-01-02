import type { BotsNews } from '../botNews'

// The person's bots as the host watches them (src/shared/botWatch.ts). A browser has no host: it answers null.

export interface BotsApi {
  /** What the host knows now. Null: nothing watches here. */
  'host.bots': { params: void; result: BotsNews | null }
}

export interface BotsEvents {
  /** Said when something of it changed. */
  'host.bots': BotsNews
}
