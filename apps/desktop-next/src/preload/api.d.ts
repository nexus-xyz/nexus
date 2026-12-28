import type { CallArgs, EventName, Events, Method, Result } from '@shared/contract'

/** `window.nexus`: the only door from a window to the host process and to main. Typed by src/shared/contract. */
export interface NexusBridge {
  /** A typed call. `app.*` methods go to main; everything else goes to the host process. */
  call<M extends Method>(method: M, ...args: CallArgs<M>): Promise<Result<M>>
  /** A typed push subscription. Returns the unsubscribe function. */
  on<E extends EventName>(event: E, fn: (payload: Events[E]) => void): () => void
  /** Runs now if the host link is up, and again after every host restart. */
  onConnected(fn: () => void): () => void
  /** The app's own zoom (50 to 200%), applied to this window's page. */
  setZoom(factor: number): void
  platform: string
  /** The system can blur what is behind a window. */
  glass: boolean
}

declare global {
  interface Window {
    /** Absent in a browser. Only services/platform reads it. */
    nexus?: NexusBridge
  }
}
