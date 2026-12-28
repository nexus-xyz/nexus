import type { World } from './world'

export interface Request {
  world: World
  /** The `:name` parts of the path. */
  params: Record<string, string>
  query: URLSearchParams
  body: unknown
  headers: Record<string, string | string[] | undefined>
}
/** `'GET /v1/orgs/:org'` and what it answers. Throw `new Refused(404, 'not_found', 'No such …')` for an error. */
export type Routes = Record<string, (request: Request) => unknown>

/** An answer that is a file, not JSON. */
export class Bytes {
  constructor(
    readonly body: Buffer,
    readonly type: string,
    readonly headers: Record<string, string> = {},
  ) {}
}

export class Refused extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    readonly details?: Record<string, unknown>,
  ) {
    super(message)
  }
}

/** An answer that is a stream of server-sent events: all of it at once, or in parts as they come. */
export class EventStream {
  constructor(readonly text: string | AsyncIterable<string>) {}
}

/** One part of `world.rest`, made on first use: `part(world, 'billing', () => ({ plan: 'pro' }))`. */
export function part<T>(world: World, name: string, make: () => T): T {
  world.rest ??= {}
  return (world.rest[name] ??= make()) as T
}
