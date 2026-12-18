// The wire between a window (renderer) and the host utility process. Each window gets its own MessagePort pair,
// created by main and handed to both ends, so streaming text never passes through the main process.

export type RpcRequest = { kind: 'req'; id: number; method: string; params?: unknown }
export type RpcResponse = { kind: 'res'; id: number; ok: true; value: unknown } | { kind: 'res'; id: number; ok: false; error: string }
export type RpcPush = { kind: 'push'; event: string; payload: unknown }
export type RpcMessage = RpcRequest | RpcResponse | RpcPush

/** Main → host (over process.parentPort). */
export type MainToHost =
  | { kind: 'attach'; windowId: number }
  | { kind: 'detach'; windowId: number }
  | { kind: 'config'; paths: HostPaths; appVersion: string; platform: string; packaged: boolean }

/** Host → main. */
export type HostToMain =
  | { kind: 'open-external'; url: string }
  | { kind: 'log'; level: 'info' | 'warn' | 'error'; message: string }
  | { kind: 'badge'; count: number }

export interface HostPaths {
  /** Electron's own userData folder (UI prefs only). */
  userData: string
  /** The bundled nexus-host binary, if any. */
  hostBinary: string | null
  home: string
  runtimeDir: string
}
