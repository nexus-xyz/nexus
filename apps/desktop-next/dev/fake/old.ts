import type { WebSocket } from 'ws'
import type { World } from './world'

// Version 1 of the engine's protocol: one call on a connection of its own, for what version 2 has no word for
// (`v1` in src/host/local.ts). A call that is not here is refused.

const calls: Record<string, (world: World) => unknown> = {
  /** The agents that this computer has. `rest.agentsHere` in a world names them. */
  wb_agent_models: ({ rest }) =>
    ['claude', 'codex'].map((agent) => {
      const here = ((rest?.agentsHere ?? ['claude']) as string[]).includes(agent)
      return { agent, path: here ? `/usr/bin/${agent}` : null, version: here ? '2.1.0' : null }
    }),
}

/** Answers a caller of version 1. Anybody else goes on to `join`. */
export function oldOr(join: (socket: WebSocket) => void, socket: WebSocket, world: World) {
  socket.once('message', (first) => {
    const { hello } = JSON.parse(String(first)) as { hello?: { protocol?: number } }
    if (hello?.protocol !== 1) {
      join(socket)
      return void socket.emit('message', first)
    }
    socket.on('message', (data) => {
      const { id, call = '' } = JSON.parse(String(data)) as { id?: number; call?: string }
      const answer = calls[call]
      socket.send(JSON.stringify(answer ? { id, ok: answer(world) } : { id, error: `The fake has no ${call}.` }))
    })
    socket.send(JSON.stringify({ hello: { version: '99.0.0' } }))
  })
}
