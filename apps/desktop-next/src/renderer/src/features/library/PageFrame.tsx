import { useQuery } from '@tanstack/react-query'
import { AlertTriangle, MessageSquarePlus } from 'lucide-react'
import { lazy, Suspense, useEffect, useEffectEvent, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useWeb } from '@/features/settings'
import { cn } from '@/lib/cn'
import { loadAgain } from '@/lib/whenLoaded'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, EmptyState, Skeleton } from '@/ui'
import type { Anchor } from '@shared/rest/pages'
import type { Units } from './exports'
import { type FrameWatch, type Lost, watchFrame } from './frameWatch'
import type { Deck } from './Presenter'
import { type Hand, noteActed, type OpenCanvas } from './openCanvas'
import { type FramedPage, usePageCalls } from './calls/usePageCalls'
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

/** Every address that a page's frame has. */
export const FRAMES = ['page-frame']
interface Want {
  kind: PageAt['kind']
  id: string
  version?: number
  live?: true
  /** Nobody asked for it: its editors typed. When it does not come, the page before stays. */
  soft?: boolean
  /** What is different from the one before. */
  name: string
}
/** `typed`: a name for what the page's editors have typed since its latest version. */
const wantOf = ({ kind, id, version, latest }: PageAt, typed: string | undefined): Want => {
  if (version) return { kind, id, version, name: String(version) }
  // The address of a share always shows what is typed by now.
  return { kind, id, name: `latest ${latest} ${typed ?? ''}`, soft: !!typed, ...(typed && kind === 'page' && { live: true }) }
}

const addressOf = ({ kind, id, version, live }: Want) => call('library.frame', { kind, id, version, live })

/**
 * A page in its own frame, and the spots a person marks in it. Until the page says that it is there, nobody sees the
 * frame: it is white. One that was refused gets one more try by itself, with a new address. Another version, or what
 * its editors type, loads behind the one that shows and takes its place, on a canvas where the person was.
 */
export function PageFrame({ at, page, typed, spots, asks, hand }: { at: PageAt; page?: string; typed?: string; spots?: Spots; asks?: Asks; hand?: Hand }) {
  const { kind, id } = at
  const web = useWeb()
  const [full, setFull] = useState(false)
  // A page that loads again is a new frame, which would leave the whole screen.
  useEffect(() => {
    const change = () => setFull(document.fullscreenElement instanceof HTMLIFrameElement)
    document.addEventListener('fullscreenchange', change)
    return () => document.removeEventListener('fullscreenchange', change)
  }, [])
  const holds = full || !!hand?.holds
  const now = wantOf(at, typed)
  const [want, setWant] = useState(now)
  /** What it stays with. That is the one that shows, unless it is an old version: the latest is what a person edits. */
  const [held, setHeld] = useState<Want>()
  if (holds && held?.id !== id) setHeld(want.id === id && want.version === now.version ? want : now)
  if (!holds && held) setHeld(undefined)
  const load = hand?.holds ? hand.load : undefined
  const next: Want = load ? { kind: page ? 'page' : kind, id: page ?? id, name: `edit ${load.n}`, soft: true, ...(load.version ? { version: load.version } : { live: true }) } : holds ? (held ?? now) : now
  // The address is short-lived, so it is read again each time. The page before stays until the new version's address is here.
  const frame = useQuery({
    queryKey: [...FRAMES, want.kind, want.id, want.name],
    queryFn: async () => ({ ...(await addressOf(want)), want }),
    gcTime: 0,
    staleTime: Infinity,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    placeholderData: (was, query) => (query?.queryKey[2] === want.id ? was : undefined),
  })
  const [tried, setTried] = useState({ of: want.name, times: 0 })
  const times = tried.of === want.name ? tried.times : 0
  const url = frame.data?.url ?? ''
  /** Two addresses of one second are the same: the frame loads again all the same. */
  const [same, setSame] = useState(0)
  const attempt = `${url} ${same} ${id} ${frame.data?.want.name}`
  const [seen, setSeen] = useState<{ attempt: string; stage: Stage }>()
  const stage = seen?.attempt === attempt ? seen.stage : 'waiting'
  /** The last one that was there. */
  const [last, setLast] = useState<{ attempt: string; url: string; id: string; about: FramedPage }>()
  const placeRef = useRef<string>(undefined)
  /** The deck that shows, and the window of its speaker. Null: the browser refused one, so it covers the app. */
  const [deck, setDeck] = useState<Deck>()
  const [speaker, setSpeaker] = useState<Window | null>()
  const again = () => {
    setSeen(undefined)
    setTried({ of: want.name, times: times + 1 })
    void frame.refetch().then(({ data }) => data?.url === url && setSame((n) => n + 1))
  }
  /** For what the code of the page asks. What somebody types now is no version. */
  const shows = frame.data?.want
  const about: FramedPage = { id: page ?? frame.data?.page ?? (kind === 'page' ? id : undefined), version: shows?.live ? undefined : frame.data?.version, preview: !!(shows?.live || shows?.soft) }
  const noted = (next: Stage) => {
    if (next === 'refused' && times === 0) return again()
    if (next === 'here' && frame.data) {
      asks?.onShown?.()
      setLast({ attempt, url, id, about })
    }
    setSeen({ attempt, stage: next })
  }

  const bad = frame.isPending ? undefined : (frame.error?.message ?? (/^(https|data):/.test(url) ? undefined : "Nexus didn't return a page."))
  const behind = last && last.id === id && last.attempt !== attempt && stage !== 'here' ? last : undefined
  // One that loads for what is typed gets there first: with a new one for each letter, none ever would.
  if ((want.name !== next.name || want.id !== next.id) && !(next.soft && want.id === next.id && (frame.isPlaceholderData || (behind && stage === 'waiting')))) setWant(next)
  const lost = behind && want.soft ? undefined : (bad ?? (stage === 'slow' ? 'It takes longer than usual. It shows here as soon as it loads.' : stage === 'refused' ? 'Your network may be blocking it. It may still open in your browser.' : undefined))
  const all = [behind && !lost ? behind : undefined, url && !bad && frame.data ? { attempt, url, about } : undefined]
  return (
    <div className="relative h-full overflow-clip">
      {all.map((one) => one && <Framed key={one.attempt} url={one.url} version={kind === 'share' || frame.data?.want.live ? undefined : frame.data?.version} at={at} placeOf={() => placeRef.current} onPlace={(place) => void (placeRef.current = place)} about={one.about} spots={spots} asks={asks} hand={hand} shown={one === behind || stage === 'here'} onStage={one.attempt === attempt ? noted : undefined} onDeck={setDeck} onSpeaker={() => (speaker && !speaker.closed ? speaker.focus() : setSpeaker(window.open('', 'nexus-presenter', 'popup,width=1200,height=760')))} />)}
      {speaker !== undefined && deck && (
        <Suspense>
          <Presenter window={speaker} title={at.title} deck={deck} name={want.name} url={() => addressOf(want).then((answer) => answer.url)} onClose={() => setSpeaker(undefined)} />
        </Suspense>
      )}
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
        stage !== 'here' &&
        !behind && (
          <div className="absolute inset-0">
            <Waiting />
          </div>
        )
      )}
    </div>
  )
}

/** The slide that a place names, from 0. */
const slideAt = (place: string | undefined) => Math.max(0, Number(/^nx-slide=(\d+)$/.exec(place ?? '')?.[1] ?? 1) - 1)

/** The speaker's view of a deck. Few people open it. */
const Presenter = lazy(() => loadAgain(async () => ({ default: (await import('./Presenter')).Presenter })))

interface FramedProps {
  about: FramedPage
  url: string
  /** Which one it is, when it has nothing that is not saved. */
  version?: number
  at: PageAt
  /** Where the person is on the canvas, from one frame to the next. */
  placeOf(): string | undefined
  onPlace(place: string): void
  spots?: Spots
  asks?: Asks
  hand?: Hand
  shown: boolean
  onStage?(stage: Stage): void
  onDeck(deck: Deck | undefined): void
  onSpeaker(): void
}

function Framed({ about, url, version, at, placeOf, onPlace, spots, asks, hand, shown: visible, onStage, onDeck, onSpeaker }: FramedProps) {
  const frame = useRef<HTMLIFrameElement>(null)
  const watch = useRef<FrameWatch>(undefined)
  const { hear: hearCall, question } = usePageCalls(frame, about)
  // Where the person is on the canvas before this one. It must not change after: the frame would move.
  const [src] = useState(() => ((place) => (place ? `${url}#${place}` : url))(placeOf()))
  const noted = useEffectEvent((stage: Stage) => onStage?.(stage))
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
  /** What the canvas said it is. Nobody hears of it before it shows. */
  const [canvas, setCanvas] = useState<{ units?: Units; notes: string[]; open?: OpenCanvas }>()
  const toDeck = (now: typeof canvas) => onDeck(now?.units?.kind === 'slides' ? { names: now.units.names, notes: now.notes, at: slideAt(placeOf()), go: (to) => tell({ nexusDesign: 1, type: 'goto', index: to }) } : undefined)
  const told = useEffectEvent((now: typeof canvas) => {
    asks?.onCanvas?.()
    if (now?.units) asks?.onUnits?.(now.units)
    hand?.onCanvas(now?.open)
    toDeck(now)
  })
  useEffect(() => {
    if (visible && canvas) told(canvas)
  }, [visible, canvas])
  const heard = useEffectEvent((event: MessageEvent) => {
    if (!event.source || event.source !== frame.current?.contentWindow) return
    if (watch.current?.heard(event.data)) return
    noteActed()
    if (hearCall(event.data)) return
    const said = fromFrame(event.data)
    if (said?.type === 'ready') {
      const { units, notes = [], source } = said
      // It says so again when its boards change. It is the same canvas, with the same changes.
      setCanvas((was) => ({ units, notes, open: was?.open ?? (units && { kind: units.kind, send: tell, source, version, changed: {} }) }))
      return tell(pins)
    }
    // The one that loads behind has nothing to say yet.
    if (!visible) return
    if (said?.type === 'view') {
      onPlace(said.place)
      return toDeck(canvas)
    }
    if (said?.type === 'change' || said?.type === 'edits' || said?.type === 'tweaks') {
      if (canvas?.open) hand?.onChange(canvas.open, event.data, said.some)
      return
    }
    if (said?.type === 'presenter') return onSpeaker()
    if (said?.type === 'fullscreen') return asks?.onFull ? asks.onFull() : present()
    if (said?.type === 'present') return present()
    if (said?.type === 'board') return asks?.onBoard?.(said)
    if (said?.type === 'escape') return pointing ? spots?.onPointing(false) : asks?.onEscape?.()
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
      {/* Without allow-same-origin it has no origin of ours, no storage, and no way to this window. A link opens beside the app, where a site has its own rules. */}
      <iframe ref={frame} title={at.title} src={src} sandbox="allow-scripts allow-popups allow-popups-to-escape-sandbox" referrerPolicy="no-referrer" onLoad={() => (watch.current?.loaded(), tell(pins), setLoaded((n) => n + 1))} aria-hidden={!visible} tabIndex={visible ? undefined : -1} className={cn('animate-fade h-full w-full border-0 bg-paper', !visible && 'pointer-events-none opacity-0')} />
      {visible && question}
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
