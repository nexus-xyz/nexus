// How a window asks for a connection of the core protocol (docs/CORE-PROTOCOL.md).

/** `local`: the service on this computer. `cloud`: Gateway. `nexus`: the person's own agent (src/shared/nexus-agent). */
export type CoreServerName = 'local' | 'cloud' | 'nexus'

/** The page → the preload script, with one end of the port. */
export interface CoreConnect {
  kind: 'nexus:core-connect'
  server: CoreServerName
}

export const isCoreConnect = (data: unknown): data is CoreConnect =>
  typeof data === 'object' && data !== null && (data as CoreConnect).kind === 'nexus:core-connect'
