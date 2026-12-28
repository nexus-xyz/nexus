import type { Watch } from '@shared/nexus-kit/protocol/client'
import { platform } from '@/services/platform'
import { core } from '@/services/core'
import { limit, openOwnTerminal, serverOf } from './server'
import { BEGIN, typedLine } from '@shared/typedLine'
import { decode, encode, encodeText, plain } from './bytes'
import { ownRuns } from './terminals'
import { inSession } from '../change'

// One command of the app's own, for what the protocol has no word for. It leaves no terminal behind.
//
// The command is typed into a shell of the person's own (`openOwnTerminal`). On a Windows computer the shell is not
// `sh`, so there the engine starts it.

export interface Ran {
  /** Null when a signal ended it, or it never ended in time. */
  code: number | null
  output: string
}

/** How long after its last output a new shell is taken to wait for a command, and how long one that says nothing is given. */
const QUIET = 250
const SILENT = 3_000

/** Windows gives a program's output only once its question for the cursor's place has an answer. No view is there to answer. */
const CURSOR = { asked: '\x1b[6n', answer: '\x1b[1;1R' }

function joined(chunks: Uint8Array[]): Uint8Array {
  const all = new Uint8Array(chunks.reduce((n, c) => n + c.length, 0))
  let at = 0
  for (const chunk of chunks) {
    all.set(chunk, at)
    at += chunk.length
  }
  return all
}

export async function runInTerminal(session: string, command: string, timeoutMs = 20_000): Promise<Ran> {
  const typed = !(serverOf(session) === 'local' && platform().os === 'windows')
  const terminal = await openOwnTerminal(session, { command: typed ? undefined : command, cols: 500, rows: 50 })
  ownRuns.add(terminal.id)
  const chunks: Uint8Array[] = []
  let watch: Watch | undefined
  let sent = false
  let answered = typed
  let quiet: ReturnType<typeof setTimeout> | undefined
  try {
    const code = await new Promise<number | null>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("The command didn't end in time.")), timeoutMs)
      // Typed once the shell has drawn its prompt and is quiet: while it still runs its start files, the system takes
      // only about a thousand bytes of a line.
      const type = () => {
        clearTimeout(quiet)
        if (sent) return
        sent = true
        write(typedLine(command)).catch(reject)
      }
      // A long command goes in pieces, none larger than the server takes. It runs at its last byte, so half of it does nothing.
      const write = async (line: string) => {
        const bytes = new TextEncoder().encode(line)
        const most = limit(session, 'terminalWriteBytes', 65_536)
        for (let at = 0; at < bytes.length; at += most) await inSession(session, 'writeTerminal', { terminal: terminal.id, data: encode(bytes.subarray(at, at + most)) })
      }
      // A shell that says nothing is typed into all the same.
      if (typed) quiet = setTimeout(type, SILENT)
      watch = core(serverOf(session)).watchTerminal(session, terminal.id, 0, (item) => {
        if (item.kind === 'ended') return reject(new Error(item.error.message))
        // The server has less than was read: it sends the terminal from its start.
        if (item.kind === 'restarted') chunks.length = 0
        if (item.kind !== 'push') return
        const { event, payload } = item.push
        if (event === 'terminalOutput') {
          chunks.push(decode(payload.data))
          if (!answered && new TextDecoder().decode(joined(chunks)).includes(CURSOR.asked)) {
            answered = true
            inSession(session, 'writeTerminal', { terminal: terminal.id, data: encodeText(CURSOR.answer) }).catch(reject)
          }
          if (typed && !sent) {
            clearTimeout(quiet)
            quiet = setTimeout(type, QUIET)
          }
        }
        if (event === 'terminalExit') {
          clearTimeout(timer)
          resolve(payload.exitCode ?? null)
        }
      })
    })
    const output = plain(new TextDecoder().decode(joined(chunks)))
    // Before it: the shell's own greeting and the line that was typed.
    const from = typed ? output.indexOf(BEGIN) : -1
    return { code, output: from < 0 ? output : output.slice(from + BEGIN.length).replace(/^\n/, '') }
  } finally {
    clearTimeout(quiet)
    watch?.end()
    void inSession(session, 'closeTerminal', { terminal: terminal.id }).catch(() => {})
  }
}
