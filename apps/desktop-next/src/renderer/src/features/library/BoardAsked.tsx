import { useRef, useState } from 'react'
import { ask } from '@/models/change'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Button } from '@/ui'
import type { BoardAsk } from '@shared/rest/pages'

export interface BoardQuestion {
  ask: BoardAsk
  board: string
}
const WORDS: Record<BoardAsk, { ask(board: string): string; action: string }> = {
  regenerate: { ask: (board) => `Regenerate ${board}? Nexus saves it as a new version.`, action: 'Regenerate' },
  variants: { ask: (board) => `Create 3 variants of ${board}? Nexus adds them under it in a new version.`, action: 'Create 3 variants' },
  keep: { ask: (board) => `Replace the original with ${board}? The original stays in the earlier versions.`, action: 'Use this variant' },
}

/** A board's menu asked for a change. The page's own scripts can do that too, so nothing runs before the press here. */
export function BoardAsked({ page, asked, done }: { page: string; asked: BoardQuestion; done(): void }) {
  const [state, setState] = useState<{ busy?: boolean; error?: string }>({})
  /** The session that is there already, when only the message did not get through. */
  const made = useRef<{ session: string; instruction: string }>(undefined)
  const words = WORDS[asked.ask]
  const go = async () => {
    setState({ busy: true })
    try {
      const { session, instruction } = (made.current ??= await call('pages.askBoard', { id: page, ...asked }))
      await ask('cloud', 'sendSessionMessage', { session, text: instruction })
      done()
      navigate('session', { session })
    } catch (error) {
      setState({ error: (error as Error).message })
    }
  }
  return (
    <div role="group" aria-label="Change this board" className="flex shrink-0 flex-wrap items-center gap-2 border-b border-border px-3 py-2">
      <span className="min-w-40 flex-1 text-sm text-foreground">
        {state.error ? <span role="alert" className="text-destructive">Couldn't start the change. {state.error}</span> : words.ask(asked.board)}
        {!state.error && <span className="block text-xs text-muted-foreground">It runs in a new session.</span>}
      </span>
      <Button size="sm" disabled={state.busy} onClick={done}>
        Cancel
      </Button>
      <Button size="sm" variant="primary" loading={state.busy} onClick={() => void go()}>
        {state.error ? 'Try again' : words.action}
      </Button>
    </div>
  )
}
