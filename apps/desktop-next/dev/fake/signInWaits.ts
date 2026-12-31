// Cloud sessions whose start waits until their person signs the agent in, as the engine tells them: the row stays
// `starting` and counts one prompt, of the kind `signIn` with no options. The login closes it, from any device, and so
// does a Stop. The engine's fake knows no such prompt, so it is put on what that sends.

interface Frame {
  id?: number
  ok?: unknown
  event?: string
  payload?: Record<string, unknown>
}
type Row = Record<string, unknown> & { id: string }
const PLANS: Record<string, string> = { claude: 'Claude', codex: 'ChatGPT' }

export class SignInWaits {
  readonly #open: Map<string, string>
  /** `waits`: the agent of each such session. `goesOn`: its start goes on. `sleeps`: its machine does, and the row is then not busy. */
  constructor(waits: Record<string, string>, private readonly goesOn: (session: string) => void, private readonly sleeps: (session: string) => boolean = () => false) {
    this.#open = new Map(Object.entries(waits))
  }

  /** The login of `session` reached its machine. */
  signedIn(session: string) {
    if (this.#open.delete(session)) this.goesOn(session)
  }
  /** Somebody signed `agent` in on the machines. */
  agentSignedIn(agent: string) {
    for (const [session, of] of this.#open) if (of === agent) this.signedIn(session)
  }
  /** A call from an app. */
  asked(call: string | undefined, session: string) {
    if (call === 'interruptSession' || call === 'deleteSession') this.#open.delete(session)
  }

  #prompts(session: string): object[] {
    const agent = this.#open.get(session)
    return agent ? [{ requestId: `signin_${session}`, kind: 'signIn', agent, summary: `Sign in to ${PLANS[agent] ?? agent} to start this session.`, options: [] }] : []
  }

  /** What the server sends, with the waits on it. `args`: of the call that it answers. */
  onto(text: string, call?: string, args: Record<string, unknown> = {}): string {
    if (this.#open.size === 0) return text
    const frame = JSON.parse(text) as Frame
    const mark = (row?: Row) => row && this.#open.has(row.id) && Object.assign(row, { state: 'starting', busy: !this.sleeps(row.id), openPrompts: 1 })
    const ok = frame.ok as { rows?: Row[]; row?: Row } | undefined
    for (const rows of [frame.payload?.rows, ok?.rows]) if (Array.isArray(rows)) (rows as Row[]).forEach(mark)
    mark(ok?.row)
    if (frame.event === 'sessionLive') Object.assign(frame.payload!, { prompts: [...(frame.payload!.prompts as object[]), ...this.#prompts(String(frame.payload!.session))] })
    if (call === 'getSession' && ok) Object.assign(ok, { prompts: [...((ok as { prompts?: object[] }).prompts ?? []), ...this.#prompts(String(args.session))] })
    return JSON.stringify(frame)
  }
}
