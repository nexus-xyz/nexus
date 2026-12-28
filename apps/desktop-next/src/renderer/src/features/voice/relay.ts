import type { Prompt, Row } from '@/models/sessions'
import type { Card } from './cards'
import { clip, sentence } from './spoken'
import type { Answer, Ending } from './stream'

// One spoken turn on its way through the session: the rows are the only source. It waits for the person's message, then
// reads the turn after it. Only the agent's prose is said: never its tools, their output, its thinking or a sub-agent's
// work. A port of crates/nexus-desktop-voice/src/relay.rs.

const STOPPED = 'The agent stopped before it finished.'
export const PLACE = 'session'

export interface Shown {
  rows: readonly Row[]
  prompts: readonly Prompt[]
  /** The agent has nothing more to do: no turn, and no message that waits. */
  atRest: boolean
}

export class Relay {
  #saidWaiting: string | undefined

  constructor(
    readonly turn: number,
    /** The session's last event when the message went out. */
    readonly since: number,
    /**
     * What streams is only the answer. Without it, a text is said once it is whole: the protocol does not say yet
     * whether a text on its way is the agent's thinking.
     */
    readonly streams: boolean,
  ) {}

  /** What the session shows of this turn now. Undefined before the agent read the message. */
  follow({ rows, prompts, atRest }: Shown): Answer | undefined {
    const at = rows.findIndex((row) => row.kind === 'user' && !row.from && row.seq !== undefined && row.seq > this.since)
    if (at < 0) return undefined
    const sent = rows[at] as Extract<Row, { kind: 'user' }>
    // Sent into a turn that runs: until the agent reads it, what follows it answers the message before.
    if (sent.midTurn && !atRest) return undefined
    const texts: string[] = []
    let writing = false
    let error: string | undefined
    let end: Ending | undefined
    for (const row of rows.slice(at + 1)) {
      if (row.kind === 'text') {
        if (row.streaming && !this.streams) continue
        writing = !!row.streaming
        texts.push(row.text)
        continue
      }
      if (row.kind === 'user' && row.sending) continue
      writing = false
      if (row.kind === 'note' && row.tone === 'error') error = row.text
      if (row.kind === 'end') {
        end = endingOf(row.status, row.error ?? error)
        break
      }
    }
    const prompt = end ? undefined : prompts.at(-1)
    const card = prompt && cardOf(prompt)
    return { prose: texts.join('\n\n'), writing: writing && !end, card, waiting: card && this.#waiting(card), end }
  }

  /** The line for the card, the first time it shows. */
  #waiting({ request, summary }: Card): string | undefined {
    if (this.#saidWaiting === request) return undefined
    this.#saidWaiting = request
    return summary.trim() ? `The agent needs your input in the ${PLACE}: ${sentence(clip(summary.trim(), 120))}` : `The agent needs your input in the ${PLACE}.`
  }
}

/** A request as voice needs it. What it asks is not always known yet, or it asks something special: then voice never answers it. */
export function cardOf(prompt: Prompt): Card {
  const { ask, kind, options, requestId: request, summary } = prompt
  // The card on the screen has no Allow either then.
  const allows = kind === 'question' || ask?.tool === 'AskUserQuestion' || options.some(({ decision }) => decision === 'allow')
  return { request, tool: ask?.tool ?? '', summary: summary || ask?.tool || '', input: ask?.input ?? {}, special: !ask || !allows || kind === 'ui' || !!prompt.feature || !!ask.feature }
}

function endingOf(status: string, error: string | undefined): Ending {
  if (status === 'completed') return { quiet: `Done. The details are in the ${PLACE}.` }
  const why = status === 'error' ? error?.split('\n').find((line) => line.trim()) : undefined
  return { broke: why ? `The agent hit an error: ${sentence(clip(why.trim(), 120))} It's in the ${PLACE}.` : STOPPED }
}
