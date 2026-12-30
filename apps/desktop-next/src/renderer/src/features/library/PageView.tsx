import { useRef, useState } from 'react'
import type { Anchor } from '@shared/rest/pages'
import type { useThreads } from './api'
import { BoardAsked, type BoardQuestion } from './BoardAsked'
import { Comments } from './Comments'
import { DataQuestion } from './data/DataQuestion'
import { CanvasStrip } from './Editing'
import { actedJustNow, type Hand, type OpenCanvas } from './openCanvas'
import { noteCanvas, noteOpened, useOpened } from './opened'
import { type Asks, type PageAt, PageFrame, versionOf } from './PageFrame'
import { usePageNews } from './usePageNews'

/** For who may edit the page. A design and a deck are edited here, where they are. */
export interface PageEditing {
  format: string
  on: boolean
  set(on: boolean): void
}

/**
 * A page and, when asked for, its comments: beside it, or under it where there is no room. `page`: the id its comments
 * are at. `pointing`: the person picks a part of the page with each press.
 */
export function PageView({ at, page, comments, session, open, onOpen, pointing, onPointing, asks, edit }: { at: PageAt; page?: string; comments: ReturnType<typeof useThreads>; session?: string; open: boolean; onOpen(open: boolean): void; pointing: boolean; onPointing(on: boolean): void; asks?: Omit<Asks, 'onBoard'>; edit?: PageEditing }) {
  const [spot, setSpot] = useState<Anchor>()
  const [active, setActive] = useState<string>()
  /** What a board's menu asked for. The one on screen stays until the person answers it. */
  const [asked, setAsked] = useState<BoardQuestion>()
  const may = !!page && !comments.none
  const editing = !!edit?.on && !!page
  const latest = at.version === 0
  // Who edits hears of it all with the draft.
  const [canvas, setCanvas] = useState<OpenCanvas>()
  const isCanvas = useOpened((all) => !!all[page || at.id]?.canvas)
  const news = usePageNews(latest && !editing ? page : undefined, at.latest, isCanvas)
  /** How often it was edited here. A share does not say its version, so after each time it loads what is there now. */
  const [edits, setEdits] = useState(0)
  const typed = !at.latest && edits ? `${edits} ${news ?? ''}` : news
  const [load, setLoad] = useState<Hand['load']>()
  const [beside, setBeside] = useState<HTMLElement | null>(null)
  const earsRef = useRef<Hand['onChange']>(undefined)
  const hand: Hand | undefined = edit && {
    holds: editing,
    load,
    onCanvas: setCanvas,
    onChange: (from, said, some) => {
      // A page can say this by itself. Then it is not the person's.
      if (actedJustNow()) {
        const { type } = said as { type: string }
        if (type === 'edits') from.changed.edits = said
        if (type === 'tweaks') from.changed.tweaks = said
        // They began on the canvas: what they changed is saved like all edits.
        if (some && !editing && latest) edit.set(true)
      }
      earsRef.current?.(from, said, some)
    },
  }
  const close = () => (setLoad(undefined), setEdits(edits + 1), edit?.set(false))
  return (
    <div className="@container flex h-full flex-col">
      {asked && page && <BoardAsked page={page} asked={asked} done={() => setAsked(undefined)} />}
      {editing && <CanvasStrip page={page} format={edit.format} canvas={canvas} listen={(to) => void (earsRef.current = to)} beside={beside} onLoad={(version) => setLoad((was) => ({ n: (was?.n ?? 0) + 1, version }))} onText={() => noteCanvas(page, undefined)} onDone={close} />}
      <div className="flex min-h-0 flex-1 flex-col @2xl:flex-row">
        <div className="relative min-h-0 min-w-0 flex-1">
          <PageFrame
            at={at}
            page={page}
            typed={typed}
            hand={hand}
            asks={{ ...asks, onShown: () => noteOpened(page || at.id), onUnits: (units) => (noteCanvas(page || at.id, units.kind), asks?.onUnits?.(units)), onBoard: comments.owner ? (next) => setAsked((was) => was ?? next) : undefined }}
            spots={
              may
                ? {
                    threads: comments.threads,
                    active,
                    spot,
                    pointing,
                    onPointing,
                    onSpot: (next) => (setSpot(next), next && onOpen(true)),
                    onThread: (thread) => (setActive(thread), onOpen(true)),
                  }
                : undefined
            }
          />
          {page && !editing && <DataQuestion page={page} title={at.title} />}
        </div>
        {editing && <div ref={setBeside} className="min-h-0 min-w-0 flex-1 border-t border-border empty:hidden @2xl:border-t-0 @2xl:border-l" />}
        {open && may && (
          <Comments
            page={{ id: page, title: at.title, version: versionOf(at), session }}
            comments={comments}
            place={{ spot, onSpot: setSpot, active, onActive: setActive }}
            pointing={pointing}
            onPointing={onPointing}
            close={() => (setSpot(undefined), onPointing(false), onOpen(false))}
            className="h-1/2 border-t @2xl:h-auto @2xl:w-72 @2xl:border-t-0 @2xl:border-l"
          />
        )}
      </div>
    </div>
  )
}
