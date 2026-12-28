import type { WebSocket } from 'ws'

/**
 * `watchTerminals`, which an engine with `terminalList` does and the engine's fake does not. Like the engine it also
 * looks by itself, as nothing says when a command starts or ends.
 */
export class TerminalList {
  #sub = 800_000
  readonly #watches = new Map<number, ReturnType<typeof setInterval>>()

  constructor(private readonly ask: (call: string, args: Record<string, unknown>) => Promise<{ ok?: unknown; error?: unknown }>) {}

  /** True when this answered the frame. */
  answer(frame: { id?: number; call?: string; args?: Record<string, unknown> }, socket: WebSocket): boolean {
    if (frame.call === 'unwatch' && this.#watches.has(Number(frame.args?.sub))) {
      this.end(Number(frame.args?.sub))
      socket.send(JSON.stringify({ id: frame.id, ok: {} }))
      return true
    }
    if (frame.call !== 'watchTerminals') return false
    const [sub, session] = [this.#sub++, String(frame.args?.session)]
    let shown: string | undefined
    const look = async (first?: boolean) => {
      const { ok, error } = await this.ask('listTerminals', { session })
      if (first) socket.send(JSON.stringify(ok ? { id: frame.id, ok: { sub } } : { id: frame.id, error }))
      if (socket.readyState !== socket.OPEN || !ok) return this.end(sub)
      const terminals = (ok as { terminals: object[] }).terminals
      const now = JSON.stringify(terminals)
      if (now === shown) return
      shown = now
      socket.send(JSON.stringify({ sub, event: 'terminalsChanged', payload: { session, reset: true, terminals } }))
    }
    this.#watches.set(sub, setInterval(() => void look(), 500))
    void look(true)
    return true
  }

  end(sub: number) {
    clearInterval(this.#watches.get(sub))
    this.#watches.delete(sub)
  }
}
