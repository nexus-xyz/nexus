import { AlertTriangle } from 'lucide-react'
import { useEffect, useEffectEvent, useReducer } from 'react'
import { Button, EmptyState } from '@/ui'
import type { Units } from '../exports'
import { Waiting } from '../PageFrame'
import { LivePage } from './LivePage'
import { canvasIn } from './markup'
import { type Parts, Source } from './Source'
import { Strip } from './Strip'
import { usePageDraft } from './usePageDraft'

export interface EditProps {
  page: string
  title: string
  format: string
  /** It is a design or a deck: that is edited on the canvas (./CanvasEdit.tsx). */
  onCanvas(kind: Units['kind']): void
  onDone(): void
}
export const endOf = (format: string) => (format === 'jsx' || format === 'md' ? format : 'html')

/** Editing a page by hand: its text, and beside it the page as it becomes. */
export function Edit({ page, title, format, onCanvas, onDone, parts }: EditProps & { parts: Parts }) {
  const [news, more] = useReducer((n: number) => n + 1, 0)
  const { draft, failure, again, leave } = usePageDraft(page, more)
  const found = useEffectEvent(onCanvas)
  useEffect(() => {
    const canvas = draft && format !== 'md' && canvasIn(draft.text)
    if (canvas) found(canvas === 'design' ? 'boards' : 'slides')
  }, [draft, format])
  return (
    <div className="@container flex h-full flex-col">
      <Strip draft={draft} leave={leave} onDone={onDone} />
      {failure && !draft ? (
        <EmptyState className="min-h-0 flex-1" icon={AlertTriangle} title="Couldn't open the page for editing" description={failure} action={<Button onClick={again}>Try again</Button>} />
      ) : (
        <div className="flex min-h-0 flex-1 flex-col @2xl:flex-row">
          <div className="min-h-0 min-w-0 flex-1">{draft ? <Source draft={draft} parts={parts} end={endOf(format)} onSave={() => void draft.save().catch(() => {})} /> : <Waiting />}</div>
          <div className="min-h-0 min-w-0 flex-1 border-t border-border @2xl:border-t-0 @2xl:border-l">
            <LivePage page={page} title={title} news={news} />
          </div>
        </div>
      )}
    </div>
  )
}
