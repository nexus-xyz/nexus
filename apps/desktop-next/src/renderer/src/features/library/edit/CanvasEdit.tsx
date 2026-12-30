import { useEffect, useEffectEvent, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Button } from '@/ui'
import { actedJustNow, type Hand, type OpenCanvas } from '../openCanvas'
import { type Canvas, type Editor, ListedCanvas, LiveCanvas } from './canvas'
import { fromCanvas } from './canvasSays'
import type { Draft } from './draft'
import { endOf } from './Edit'
import { canvasIn, type Edits } from './markup'
import { type Parts, Source } from './Source'
import { Strip } from './Strip'
import { usePageDraft } from './usePageDraft'

export interface CanvasEditProps {
  page: string
  format: string
  /** The one that shows. It stays where it is. */
  canvas: OpenCanvas | undefined
  /** Gets what the person changes on it. */
  listen(to: Hand['onChange'] | undefined): void
  /** Where the source goes when the person asks for it. */
  beside: HTMLElement | null
  onLoad(version?: number): void
  /** The page has no canvas any more: it is edited as text. */
  onText(): void
  onDone(): void
}

const changedOn = ({ changed }: OpenCanvas): Edits => {
  const [edits, tweaks] = [fromCanvas(changed.edits), fromCanvas(changed.tweaks)]
  return { parts: edits?.type === 'edits' ? edits.parts : [], moves: edits?.type === 'edits' ? edits.moves : [], tweaks: tweaks?.type === 'tweaks' ? tweaks.tweaks : {} }
}

/** Editing a design or a deck by hand: on the canvas that is open. This is the strip over it, and its source. */
export function CanvasEdit({ page, format, canvas, listen, beside, onLoad, onText, onDone, parts }: CanvasEditProps & { parts: Parts }) {
  const { draft, failure, again, leave, textOf, sourceOf } = usePageDraft(page)
  const [source, setSource] = useState(false)
  const [note, setNote] = useState<string>()
  const editorRef = useRef<Editor>(undefined)
  // Only a design in HTML tells of each step, and only a pages host that names the source it showed.
  const live = !canvas ? undefined : format === 'html' && canvas.kind === 'boards' && !!canvas.source
  const load = useEffectEvent(onLoad)
  const text = useEffectEvent(onText)
  const hear = useEffectEvent(listen)
  useEffect(() => {
    if (draft && !canvasIn(draft.text)) text()
  }, [draft])
  useEffect(() => {
    if (!draft || live === undefined) return
    const make = (hands: { draft: Draft }) => {
      const all = { ...hands, textOf, source: sourceOf, load, acted: actedJustNow, changed: () => setNote(made.note) }
      return live ? new LiveCanvas(all) : new ListedCanvas(all)
    }
    const made: Editor = make({ draft })
    editorRef.current = made
    hear((from, data) => {
      const said = fromCanvas(data)
      if (said) made.hears(from, said)
    })
    return () => {
      hear(undefined)
      editorRef.current = undefined
      made.stop()
      setNote(undefined)
    }
  }, [draft, live, textOf, sourceOf])
  useEffect(() => {
    // The editor is made by the effect before this one, for the same draft.
    if (draft && canvas) void editorRef.current?.shows(canvas satisfies Canvas, () => changedOn(canvas))
  }, [draft, live, canvas])
  return (
    <>
      <Strip draft={draft} note={failure && !draft ? `Couldn't open the page for editing. ${failure}` : note} leave={leave} onDone={onDone}>
        {failure && !draft && (
          <Button size="sm" onClick={again}>
            Try again
          </Button>
        )}
        <Button size="sm" variant="ghost" aria-pressed={source} disabled={!draft} onClick={() => setSource(!source)}>
          Source
        </Button>
      </Strip>
      {source && draft && beside && createPortal(<Source draft={draft} parts={parts} end={endOf(format)} onSave={() => void draft.save().catch(() => {})} />, beside)}
    </>
  )
}
