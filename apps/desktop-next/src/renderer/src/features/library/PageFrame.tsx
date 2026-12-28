import { useQuery } from '@tanstack/react-query'
import { AlertTriangle, MessageSquarePlus } from 'lucide-react'
import { useEffect, useEffectEvent, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useWeb } from '@/features/settings'
import { cn } from '@/lib/cn'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, EmptyState, Skeleton } from '@/ui'
import type { Anchor } from '@shared/rest/pages'
import type { Units } from './exports'
import { type FrameWatch, type Lost, watchFrame } from './frameWatch'
import { type Box, fromFrame, type FromFrame, pinsFor, sameSpot } from './spots'
import type { Thread } from './threads'

/** Which page, and which version of it. `version` 0: the latest, which is `latest` now. */
export interface PageAt {
  kind: 'page' | 'share'
  id: string
  title: string
  version: number
  latest: number
}
export const versionOf = ({ version, latest }: PageAt) => version || latest

/** What the page asks for besides comments. It is only asked: the person's own press comes before anything runs. */
export interface Asks {
  /** The page is on the screen. */
  onShown?(): void
  /** The canvas is there: its boards or its slides. */
  onUnits?(units: Units): void
  /** It is a canvas, and it is ready. */
  onCanvas?(): void
  /** Full view, on or off. Without it the page takes the whole screen. */
  onFull?(): void
  /** Escape, with nothing on the canvas to clear. */
  onEscape?(): void
  onBoard?(asked: Extract<FromFrame, { type: 'board' }>): void
}

interface Spots {
  threads: readonly Thread[]
  /** The thread the person looks at. */
  active?: string
  /** What the comment being written is about. */
  spot?: Anchor
  onSpot(spot: Anchor | undefined): void
  onThread(thread: string): void
  /** Each press picks a part of the page to comment on. */
  pointing?: boolean
  onPointing(on: boolean): void
}

/** How an attempt to show a page goes. */
type Stage = 'waiting' | 'here' | Lost

/**
 * A page in its own frame, and the spots a person marks in it. Until the page says that it is there, nobody sees the
 * frame: it is white. One that was refused gets one more try by itself, with a new address.
 */
export function PageFrame({ at, spots, asks }: { at: PageAt; spots?: Spots; asks?: Asks }) {
  const { kind, id, version, latest } = at
  const web = useWeb()
  // The address is short-lived, so it is read again each time. The page before stays until the new version's address is here.
  const frame = useQuery({
    queryKey: ['library', 'frame', kind, id, version || `latest:${latest}`],
    queryFn: () => call('library.frame', { kind, id, version: version || undefined }),
    gcTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    placeholderData: (was, query) => (query?.queryKey[3] === id ? was : undefined),
  })
  const of = `${kind} ${id} ${version || latest}`
  const [tried, setTried] = useState({ of, times: 0 })
  const times = tried.of === of ? tried.times : 0
  const url = frame.data?.url ?? ''
  /** Two addresses of one second are the same: the frame loads again all the same. */
  const [same, setSame] = useState(0)
  const attempt = `${url} ${same}`
  const [seen, setSeen] = useState<{ attempt: string; stage: Stage }>()
  const stage = seen?.attempt === attempt ? seen.stage : 'waiting'
  const again = () => {
    setSeen(undefined)
    setTried({ of, times: times + 1 })
    void frame.refetch().then(({ data }) => data?.url === url && setSame((n) => n + 1))
  }
  const noted = (next: Stage) => {
    if (next === 'refused' && times === 0) return again()
    if (next === 'here') asks?.onShown?.()
    setSeen({ attempt, stage: next })
  }

  const bad = frame.isPending ? undefined : (frame.error?.message ?? (/^(https|data):/.test(url) ? undefined : "Nexus didn't return a page."))
  const lost = bad ?? (stage === 'slow' ? 'It takes longer than usual. It shows here as soon as it loads.' : stage === 'refused' ? 'Your network may be blocking it. It may still open in your browser.' : undefined)
  return (
    <div className="relative h-full overflow-clip">
      {url && !bad && <Framed key={attempt} url={url} at={at} spots={spots} asks={asks} shown={stage === 'here'} onStage={noted} />}
      {lost ? (
        <div role="alert" className="scroll-y absolute inset-0">
          <EmptyState
            className="min-h-full"
            icon={AlertTriangle}
            title="Couldn't show this artifact"
            description={lost}
            action={
              <span className="flex flex-wrap justify-center gap-2">
                <Button loading={frame.isFetching} onClick={again}>
                  Try again
                </Button>
                <Button onClick={() => web.open(`/${kind === 'page' ? 'pages' : 'artifacts'}/${encodeURIComponent(id)}`)}>Open in browser</Button>
              </span>
            }
          />
        </div>
      ) : (
        stage !== 'here' && (
          <div className="absolute inset-0">
            <Waiting />
          </div>
        )
      )}
    </div>
  )
}

function Framed({ url, at, spots, asks, shown: visible, onStage }: { url: string; at: PageAt; spots?: Spots; asks?: Asks; shown: boolean; onStage(stage: Stage): void }) {
  const frame = useRef<HTMLIFrameElement>(null)
  const watch = useRef<FrameWatch>(undefined)
  const noted = useEffectEvent(onStage)
  // Before the frame can say anything.
  useLayoutEffect(() => {
    const mine = watchFrame({ here: () => noted('here'), lost: (why) => noted(why) })
    watch.current = mine
    return () => mine.end()
  }, [])
  const [passage, setPassage] = useState<{ anchor: Anchor; box?: Box }>()
  /** The passage that has a comment by now: it is not offered again before another one is marked. */
  const [taken, setTaken] = useState<Anchor>()
  const { threads, active, pointing = false } = spots ?? {}
  const shown = versionOf(at)
  const pins = useMemo(() => pinsFor((threads ?? []).flatMap(({ root }) => (root.pin && !root.resolved ? [{ id: root.id, pin: root.pin, version: root.version }] : [])), shown, active), [threads, shown, active])
  // The frame has no origin to name: scripts there run without one. Only places go in.
  const tell = (message: object) => frame.current?.contentWindow?.postMessage(message, '*')
  const present = () => {
    if (document.fullscreenElement) return void document.exitFullscreen().catch(() => {})
    void frame.current?.requestFullscreen().catch(() => asks?.onFull?.())
  }
  const heard = useEffectEvent((event: MessageEvent) => {
    if (!event.source || event.source !== frame.current?.contentWindow) return
    if (watch.current?.heard(event.data)) return
    const said = fromFrame(event.data)
    if (said?.type === 'fullscreen') return asks?.onFull ? asks.onFull() : present()
    if (said?.type === 'present') return present()
    if (said?.type === 'board') return asks?.onBoard?.(said)
    if (said?.type === 'escape') return pointing ? spots?.onPointing(false) : asks?.onEscape?.()
    if (said?.type === 'ready') {
      asks?.onCanvas?.()
      if (said.units) asks?.onUnits?.(said.units)
      return tell(pins)
    }
    if (!spots) return
    if (said?.type === 'passage') {
      setPassage(said.anchor && { anchor: said.anchor, box: said.box })
      if (!sameSpot(said.anchor, taken)) setTaken(undefined)
    } else if (said?.type === 'pin') spots.onSpot(said.anchor)
    else if (said?.type === 'pin-cancel') spots.spot?.pin && spots.onSpot(undefined)
    else if (said?.type === 'pin-open') threads?.some(({ root }) => root.id === said.thread) && spots.onThread(said.thread)
  })
  useLayoutEffect(() => {
    const hear = (event: MessageEvent) => heard(event)
    window.addEventListener('message', hear)
    return () => window.removeEventListener('message', hear)
  }, [])
  useEffect(() => {
    tell(pins)
    if (active) tell({ nexusDesign: 1, type: 'focus', id: active })
  }, [pins, active])

  // The script that hears it comes with the first time. A new version of the page is a new frame, and gets it again.
  const [loaded, setLoaded] = useState(0)
  const point = useEffectEvent(async (on: boolean) => {
    if (on && !(await call('app.pointInPage', { url }).catch(() => false))) {
      notify("Couldn't turn on commenting in this page. You can still select text to comment on it.")
      return spots?.onPointing(false)
    }
    tell(pins)
    tell({ nexusDesign: 1, type: 'point', on })
  })
  const pointed = useRef(false)
  useEffect(() => {
    if (!loaded || (!pointing && !pointed.current)) return
    pointed.current = pointing
    void point(pointing)
  }, [pointing, loaded])
  // A deck does not see by itself that it has the whole screen.
  useEffect(() => {
    const change = () => tell({ nexusDesign: 1, type: 'presenting', on: document.fullscreenElement === frame.current })
    document.addEventListener('fullscreenchange', change)
    return () => document.removeEventListener('fullscreenchange', change)
  }, [])

  const box = passage?.box
  return (
    <>
      {/* Scripts only: without allow-same-origin it has no origin of ours, no storage, and no way to this window. */}
      <iframe ref={frame} title={at.title} src={url} sandbox="allow-scripts" referrerPolicy="no-referrer" onLoad={() => (watch.current?.loaded(), tell(pins), setLoaded((n) => n + 1))} aria-hidden={!visible} tabIndex={visible ? undefined : -1} className={cn('animate-fade h-full w-full border-0 bg-paper', !visible && 'pointer-events-none opacity-0')} />
      {visible && spots && passage && !sameSpot(passage.anchor, taken) && (
        <Button
          size="sm"
          icon={MessageSquarePlus}
          className="animate-pop absolute shadow-pop"
          // Over the passage, or under it at the top of the page, and always inside the pane.
          style={{ top: box ? `clamp(8px, ${box.y < 44 ? box.y + box.h + 8 : box.y - 36}px, calc(100% - 36px))` : 8, left: box ? `clamp(8px, ${Math.round(box.x)}px, calc(100% - 116px))` : 8 }}
          onClick={() => (setTaken(passage.anchor), spots.onSpot(passage.anchor))}
        >
          Comment
        </Button>
      )}
    </>
  )
}

/** Text in the column where the page will stand. After a while it says that it still loads. */
export function Waiting() {
  const [long, setLong] = useState(false)
  useEffect(() => {
    const timer = setTimeout(() => setLong(true), 6_000)
    return () => clearTimeout(timer)
  }, [])
  return (
    <div role="status" aria-label="Loading the page" className="mx-auto flex max-w-180 flex-col gap-4 px-8 py-8">
      <Skeleton width="42%" className="mb-2 h-4" />
      <Skeleton width="94%" />
      <Skeleton width="88%" />
      <Skeleton width="61%" />
      {long && <p className="animate-fade text-sm text-muted-foreground">Still loading. This is taking longer than usual.</p>}
    </div>
  )
}
