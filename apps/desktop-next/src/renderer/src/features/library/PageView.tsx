import { useState } from 'react'
import type { Anchor } from '@shared/rest/pages'
import type { useThreads } from './api'
import { BoardAsked, type BoardQuestion } from './BoardAsked'
import { Comments } from './Comments'
import { noteCanvas, noteOpened } from './opened'
import { type Asks, type PageAt, PageFrame, versionOf } from './PageFrame'

/**
 * A page and, when asked for, its comments: beside it, or under it where there is no room. `page`: the id its comments
 * are at. `pointing`: the person picks a part of the page with each press.
 */
export function PageView({ at, page, comments, session, open, onOpen, pointing, onPointing, asks }: { at: PageAt; page?: string; comments: ReturnType<typeof useThreads>; session?: string; open: boolean; onOpen(open: boolean): void; pointing: boolean; onPointing(on: boolean): void; asks?: Omit<Asks, 'onBoard'> }) {
  const [spot, setSpot] = useState<Anchor>()
  const [active, setActive] = useState<string>()
  /** What a board's menu asked for. The one on screen stays until the person answers it. */
  const [asked, setAsked] = useState<BoardQuestion>()
  const may = !!page && !comments.none
  return (
    <div className="@container flex h-full flex-col">
      {asked && page && <BoardAsked page={page} asked={asked} done={() => setAsked(undefined)} />}
      <div className="flex min-h-0 flex-1 flex-col @2xl:flex-row">
        <div className="min-h-0 min-w-0 flex-1">
          <PageFrame
            at={at}
            asks={{ ...asks, onShown: () => noteOpened(page || at.id), onUnits: (units) => (noteCanvas(page || at.id, units), asks?.onUnits?.(units)), onBoard: comments.owner ? (next) => setAsked((was) => was ?? next) : undefined }}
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
        </div>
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
