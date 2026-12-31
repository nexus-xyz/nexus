// Gateway's REST API, for what the core protocol has no words for: settings, billing, catalog…
//
// One file per domain in this folder. Each adds its calls to `RestApi` and exports their handlers. Nothing else lists
// them: `rest/index.ts` finds the files. The handlers run where the token is: in the host process, or in a browser.

/** Each domain merges its calls in: `'orgs.list': { params: void; result: Org[] }`. */
// eslint-disable-next-line @typescript-eslint/no-empty-object-type
export interface RestApi {}

export interface Rest {
  get<T>(path: string): Promise<T>
  /** `get`, for a fact that several features show (`Gateway.shared`). Those are read by this only. */
  shared<T>(path: string): Promise<T>
  post<T>(path: string, body?: unknown, headers?: Record<string, string>): Promise<T>
  put<T>(path: string, body?: unknown, headers?: Record<string, string>): Promise<T>
  patch<T>(path: string, body?: unknown): Promise<T>
  delete<T>(path: string): Promise<T>
  /** POSTs a file as it is (`type`, such as `image/png`); the answer is JSON. */
  upload<T>(path: string, bytes: Uint8Array, type: string): Promise<T>
  /** A file, in base64, with the headers that say what it is. */
  file(path: string, time: number): Promise<{ data: string; headers: Headers }>
  /** For a call that `post` does not fit (./errors/once.ts). */
  readonly base: string
  headers(method: string, path: string): Record<string, string>
}

type Of<Domain extends string> = Extract<keyof RestApi, `${Domain}.${string}`>
type Call<M extends keyof RestApi> = RestApi[M] extends { params: infer P; result: infer R } ? (params: P, rest: Rest) => Promise<R> : never

export type RestHandlers = Record<string, (params: unknown, rest: Rest) => Promise<unknown>>

/** The handlers of one domain. A missing one, or one with a wrong shape, is a type error. */
export const defineRest = <Domain extends string>(handlers: { [M in Of<Domain>]: Call<M> }): RestHandlers => handlers as unknown as RestHandlers

/** The same for a domain that few people use: `load` gets its handlers with the first call. `names` has to name them all. */
export const defineLater = <Domain extends string>(names: { [M in Of<Domain>]: true }, load: () => Promise<RestHandlers>): RestHandlers =>
  Object.fromEntries(Object.keys(names).map((name) => [name, async (params: unknown, rest: Rest) => (await load())[name]!(params, rest)]))
