import { memo, type ReactNode, Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { elementScroll, useVirtualizer } from '@tanstack/react-virtual'
import { keepPlace, placeOf } from '@/models/places'
import { ArrowDown } from 'lucide-react'
import { openAgain, readBack, readOn, type Row, rowAt, useLive, useServerOf, useSessionRow, useWantedMessage } from '@/models/sessions'
import { part } from '@/models/registry'
import { cn } from '@/lib/cn'
import { Button, glideFrom, IconButton, Skeleton } from '@/ui'
import { travels } from '@/ui/motion'
import { anyOf, goTo, later, mark, moved, onJump, patternOf, useTarget } from '../find'
import { fold, type Item, sameItem, type StepRow, withThoughts } from '../folds'
import { useEditing } from '../editing'
import { reveal, useOpened } from '../foldState'
import { useSettings } from '@/models/settings'
import { Cite } from './Cite'
import { rowsAhead } from '../ahead'
import { heightOf } from '../height'
import { LANE } from '../lane'
import { NowLine } from './NowLine'
import { RowView } from './RowView'
import { StepsCard } from './StepsCard'
import { Minimap } from './Minimap'
import { marksOf, tailOf, withTail } from '../minimap'
import { useBegins } from '../begins'
import { withoutWaiting } from '../conversation'

const AgentGroup = part(() => import('./AgentGroup').then((m) => m.AgentGroup), 'first')
const StartLine = part<{ session: string }>(() => import('./StartLine').then((m) => m.StartLine))

/** The heights that rows had in the sessions that were open last, by key: one that opens again is right at once. */
const measured = new Map<string, ReadonlyMap<unknown, number>>()
const MEASURED = 12
/** The column of a wide window, in px. */
const COLUMN = 720

/** How long the words stay marked that a search over all sessions found. */
const MARKED = 6_000

/**
 * The transcript. Only the rows near the screen are in the page. At the end, it stays at the end while the answer
 * grows; anywhere else, what the person reads does not move.
 */
export function Transcript({ session }: { session: string }) {
  const drawn = useLive(session, (s) => s.rows)
  const logged = useLive(session, (s) => s.settled)
  const queue = useLive(session, (s) => s.queue)
  // What waits in the queue is in none of the streamed rows, so a token does not look for it again.
  const settled = useMemo(() => withoutWaiting(logged, queue), [logged, queue])
  const rows = useMemo(() => (settled === logged ? drawn : [...settled, ...drawn.slice(logged.length)]), [drawn, logged, settled])
  const busy = useLive(session, (s) => s.turn !== undefined)
  // 0: all of the session is in `rows`. Else older ones come in above, out of sight.
  const from = useLive(session, (s) => s.from)
  const failed = useLive(session, (s) => !!s.stuck)
  const scroller = useRef<HTMLDivElement>(null)
  const own = useOpened(session)
  // Cards that would have folded by themselves while the person read further up. They stay as they are until then.
  const [kept, setKept] = useState<ReadonlySet<string>>(() => new Set())
  const opened = useMemo(() => (kept.size ? { ...own, open: new Set([...own.open, ...kept]) } : own), [own, kept])
  // Folding 1,000 rows takes longer than a token may: what streams is its own line after what is folded already.
  const streamed = rows.slice(settled.length)
  const answers = streamed.some(({ kind }) => kind !== 'user' && kind !== 'thinking')
  const folded = useMemo(() => fold(settled, opened, busy && !answers), [settled, opened, busy, answers])
  const items = useMemo(() => {
    const streamed = rows.slice(settled.length)
    if (!streamed.length) return folded
    const thinks = streamed.every((row): row is StepRow => row.kind === 'thinking')
    return thinks ? withThoughts(folded, streamed, opened) : [...folded, ...streamed.map((row): Item => ({ kind: 'row', key: row.key, row }))]
  }, [folded, opened, rows, settled])
  // The list measures again when this changes, so it changes with the keys and not with the words.
  const tail = items.slice(folded.length).map(({ key }) => key).join('\n')
  const keyOf = useMemo(() => {
    const after = tail ? tail.split('\n') : []
    return (at: number) => folded[at]?.key ?? after[at - folded.length] ?? 'now'
  }, [folded, tail])
  // What was there when it opened does not animate in.
  const [seen] = useState(() => new Set(items.map(({ key }) => key)))
  const [began, setBegan] = useState(from)
  if (began !== from) {
    setBegan(from)
    for (const { key } of items) seen.add(key)
  }
  const [atEnd, setAtEnd] = useState(true)
  // What the person reads does not fold away under them. Back at the end, it does.
  const last = items.at(-1)
  const liveCard = last?.kind === 'steps' && last.live ? last.key : undefined
  const [wasLive, setWasLive] = useState(liveCard)
  if (wasLive !== liveCard) {
    setWasLive(liveCard)
    if (wasLive && !atEnd) setKept(new Set([...kept, wasLive]))
  }
  if (atEnd && kept.size) setKept(new Set())
  const begins = useBegins(session)
  const count = items.length + (busy || begins ? 1 : 0)
  // What came in since the person left the end.
  const newest = rows.at(-1)?.key
  // A visible command already offers its own action. Only a folded one needs it on the working line.
  const showsLast = last?.kind === 'steps' ? (last.open || last.rows.length === 1) && last.rows.at(-1)?.key === newest : last?.key === newest
  const saysWaits = last?.kind === 'steps' && last.live && last.rows.some(({ kind }) => kind === 'tool')
  const [readTo, setReadTo] = useState(newest)
  if (atEnd && readTo !== newest) setReadTo(newest)
  // Counted from the end, for older rows come in too.
  const fresh = useMemo(() => {
    const at = atEnd ? -1 : rows.findLastIndex(({ key }) => key === readTo)
    return at < 0 ? 0 : rows.length - 1 - at
  }, [atEnd, readTo, rows])
  const edited = useEditing((all) => all[session]?.seq)
  const pinPrompt = useSettings((s) => s.pinPrompt)
  const finding = useTarget((s) => s.finding && s.session === session)

  const column = useRef(COLUMN)
  const [heights] = useState(() => measured.get(session))
  /** How far the last step of the scroll went, in px. Down is positive. */
  const speed = useRef(0)
  /**
   * Where the view stood last: where the person scrolled to, or where the page put it. The browser tells of both in one
   * event when they fall into one frame, and what differs from here is the person's part.
   */
  const stood = useRef(0)
  /** The keys of the rows where the selected words begin and end. */
  const selected = useRef<[string, string]>(undefined)
  /** The first picture has no rows above the window: each one more makes the session open later. */
  const [wide, setWide] = useState(false)
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined
    const frame = requestAnimationFrame(() => (timer = setTimeout(() => setWide(true))))
    return () => {
      cancelAnimationFrame(frame)
      clearTimeout(timer)
    }
  }, [])
  // What is ahead of the screen comes in a few rows in a frame: a fast scroll asked for all of them in one, which then
  // came late. `there`: the rows that were in the page as this frame began. `now`: those of the last draw.
  const there = useRef<ReadonlySet<unknown>>(new Set())
  const now = useRef<ReadonlySet<unknown>>(new Set())
  const more = useRef(false)
  const waits = useRef(false)
  const [, drawMore] = useState(0)
  /** Rows are drawn ahead by how far they are, not by their number: the more the faster it goes. */
  const near = ({ startIndex, endIndex, count }: { startIndex: number; endIndex: number; count: number }) => {
    const rows = list.measurementsCache
    const height = list.scrollRect?.height ?? 800
    const top = list.scrollOffset ?? 0
    // A slow scroll has as much as a list at rest, so a step brings in only the rows of that step.
    const ahead = list.isScrolling ? Math.min(Math.max(height / 2, Math.abs(speed.current) * 2.5), height * 3) : height / 2
    const [above, below] = !wide ? [0, height / 2] : speed.current < 0 ? [ahead, height / 2] : [height / 2, ahead]
    const { first, last, more: cut } = rowsAhead({ rows, from: startIndex, to: Math.min(endIndex, count - 1), top, height, above, below, up: speed.current < 0, there: there.current, now: now.current })
    // While a screen's height of it is there the next step of the scroll brings the rest, which saves a draw in each frame.
    const drawn = speed.current < 0 ? top - (rows[first]?.start ?? 0) : (rows[last]?.end ?? 0) - top - height
    more.current = cut && !(list.isScrolling && drawn > height)
    const range = Array.from({ length: last - first + 1 }, (_, at) => first + at)
    // Rows with selected words stay in the page, or the selection would go with them.
    const ends = selected.current?.map((key) => items.findIndex((item) => item.key === key)).sort((a, b) => a - b)
    if (!ends || ends[0]! < 0 || ends[1]! - ends[0]! > SELECTED) return range
    const held = Array.from({ length: ends[1]! - ends[0]! + 1 }, (_, at) => ends[0]! + at)
    return [...new Set([...held, ...range])].sort((a, b) => a - b)
  }

  // At the end it stays there, also when the box below grows or a row does: only the person's own scroll leaves it, or a
  // jump they ask for. The browser moves the scroll too, as rows turn out shorter or older ones come in: that is not theirs.
  const stuck = useRef(true)
  /** When the person did something that scrolls. */
  const acted = useRef(-Infinity)
  /** They still hold it: the bar, or a selection that goes on. */
  const held = useRef(false)
  /** Where the view was put last, or was when the browser told of a scroll. */
  const put = useRef(0)
  /** How far they went up from there, in px, until the browser tells the list of it. */
  const untold = useRef(0)
  /** The person scrolled up, and the browser has not told of it yet. Rows that turn out shorter leave the view at its end. */
  const wentUp = (view: Element, heard: Height) => (held.current || performance.now() - acted.current < SCROLLS) && view.scrollTop < put.current - 1 - grew(view, heard) && view.scrollHeight - view.scrollTop - view.clientHeight > 48

  // eslint-disable-next-line react-hooks/incompatible-library
  const list = useVirtualizer({
    count,
    getScrollElement: () => scroller.current,
    estimateSize: (at) => {
      const item = items[at]
      return heights?.get(keyOf(at)) ?? guessOf(item, column.current) + gapBefore(items[at - 1], item)
    },
    getItemKey: keyOf,
    rangeExtractor: near,
    // A row that turns out taller than its guess moves the others in the same frame. With a draw, that is one too late.
    directDomUpdates: true,
    // It opens at the end: from the top, it would draw the first rows only to throw them away.
    initialOffset: 1e9,
    paddingStart: 24,
    paddingEnd: 24,
    anchorTo: 'end',
    followOnAppend: true,
    scrollEndThreshold: 48,
    scrollToFn: (to, options, list) => {
      const view = list.scrollElement
      // It makes up for rows that changed their height, from where it last heard that the view stood.
      if (view && options.adjustments !== undefined && wentUp(view, list.scrollRect)) {
        stuck.current = false
        untold.current += view.scrollTop - put.current
      }
      elementScroll(to + untold.current, options, list)
      put.current = view?.scrollTop ?? 0
      // Down is the list making room for rows above. Up is a jump that the person asked for, and leaves the end as they do.
      stood.current = Math.max(stood.current, put.current)
    },
    // From its own numbers: `isAtEnd` reads the page, which lays it out once more on every scroll.
    onChange: (now) => setAtEnd(leftIn(now) <= 48),
  })

  useLayoutEffect(() => {
    now.current = new Set(list.getVirtualItems().map(({ key }) => key))
    if (waits.current) return
    waits.current = true
    // After this frame is on the screen, so that the next rows are part of the next one.
    requestAnimationFrame(() =>
      setTimeout(() => {
        waits.current = false
        there.current = now.current
        if (more.current) drawMore((n) => n + 1)
      }),
    )
  })

  /** What the scroll listener reads of the last draw. */
  const drawnItems = useRef(items)
  drawnItems.current = items
  // It opens at the end, and comes back out of hiding where it was. What came meanwhile does not animate in.
  const back = useRef(false)
  if (back.current) {
    for (const { key } of items) seen.add(key)
    // The list keeps its place among new rows only while it is in the page. Without this it draws the rows that are at
    // its old number of px now, and then the right ones.
    if (!list.scrollElement && list.scrollOffset !== null) {
      const was = placeOf(session).transcript
      const at = stuck.current || !was ? -1 : items.findIndex(({ key }) => key === was.key)
      if (stuck.current) list.scrollOffset = 1e9
      else if (at >= 0 && list.getTotalSize() > 0) list.scrollOffset = (list.measurementsCache[at]?.start ?? 0) + was!.offset
    }
  }
  useLayoutEffect(() => {
    if (stuck.current) list.scrollToEnd()
    const frame = requestAnimationFrame(() => (back.current = false))
    return () => {
      cancelAnimationFrame(frame)
      back.current = true
    }
  }, [list])
  const content = useRef<HTMLDivElement>(null)
  /** The list sets the height of this one, and where its rows stand. */
  const hold = useCallback((node: HTMLDivElement | null) => {
    content.current = node
    list.containerRef(node)
  }, [list])
  /** The line under the title bar, there while something has gone under it. Set on the page: a scroll draws nothing. */
  const under = useRef<HTMLDivElement>(null)
  const empty = count === 0
  // A press that opens or closes something: the rows it moves go from where they were on the screen, as one block. The
  // list places them at once, in a draw or two; each time, what moved goes on from there.
  const pressed = useRef<{ places: Map<unknown, number>; at: number }>(null)
  const press = ({ target }: { target: EventTarget }) => (pressed.current = target instanceof Element && target.closest('[data-header]') ? null : { places: new Map(list.getVirtualItems().map(({ key, start }) => [key, start - scroller.current!.scrollTop])), at: performance.now() })
  const glide = useCallback(() => {
    const [now, view] = [pressed.current, scroller.current]
    if (!now || !view) return
    if (performance.now() - now.at > 400) return void (pressed.current = null)
    const [top, height] = [view.scrollTop, view.clientHeight]
    // A row that was not in the page goes with the one above it.
    let by = 0
    for (const { key, index, start, size } of list.getVirtualItems()) {
      const place = start - top
      const was = now.places.get(key)
      if (was !== undefined) by = was - place
      now.places.set(key, place)
      const seen = Math.min(place, place + by) < height && Math.max(place, place + by) + size > 0
      const row = Math.abs(by) >= 1 && Math.abs(by) < height && seen && content.current?.querySelector<HTMLElement>(`[data-index="${index}"]`)
      if (row) glideFrom(row, by)
    }
  }, [list])
  useLayoutEffect(glide)
  useEffect(() => {
    const view = scroller.current
    if (!view || !content.current) return
    // The list says that it is past the end until its first scroll, and that one is not a scroll up.
    stood.current = Math.min(list.scrollOffset ?? 0, view.scrollTop)
    let total = list.getTotalSize()
    const act = () => (acted.current = performance.now())
    // Tab can bring a button of a row into view from anywhere. What is typed scrolls nothing.
    const key = ({ key, target }: KeyboardEvent) => void ((key === 'Tab' || key.startsWith('Page') || !(target instanceof Element && target.closest('input, textarea, [contenteditable]'))) && act())
    const press = () => (held.current = true)
    // Letting go of the scroll bar says nothing, so the next move of the pointer does.
    const release = ({ type, buttons }: PointerEvent) => {
      if (!held.current || (type === 'pointermove' && buttons > 0)) return
      held.current = false
      act()
    }
    const toEnd = () => {
      view.scrollTop = view.scrollHeight
      stood.current = put.current = view.scrollTop
    }
    const scrolled = () => {
      // The list's numbers, not the page's: it has just drawn, and reading the page now would lay it out again.
      const now = list.scrollOffset ?? 0
      const was = stood.current
      stood.current = now
      put.current = now
      untold.current = 0
      speed.current = now - was
      if (leftIn(list) <= 48) stuck.current = true
      else if (stuck.current) {
        // Up is the person. So is a move while nothing changed: a screen reader brought a row into view.
        const theirs = held.current || performance.now() - acted.current < SCROLLS || list.getTotalSize() === total
        if (now < was - 1 - grew(view, list.scrollRect) && theirs) stuck.current = false
        else toEnd()
      }
      total = list.getTotalSize()
      under.current?.toggleAttribute('data-under', now > 1)
      // Where they read, for when they come back. At the end there is nothing to keep.
      const row = stuck.current ? undefined : list.getVirtualItemForOffset(now)
      ahead.current?.()
      keepPlace(session, { transcript: row && { key: String(row.key), offset: Math.round(now - row.start) } })
    }
    let edge = view.getBoundingClientRect().top
    const resized = new ResizeObserver((all) => {
      // A bar that comes or goes above the list moves its top edge. What the person reads stays where it is on the screen.
      if (all.some(({ target, contentRect }) => target === view && contentRect.height > 0)) {
        const moved = view.getBoundingClientRect().top - edge
        edge += moved
        if (!stuck.current && moved && view.scrollTop > 1) {
          view.scrollTop += moved
          put.current = view.scrollTop
        }
      }
      for (const { target, contentRect } of all) if (target === content.current && contentRect.width > 0) column.current = contentRect.width - 48
      if (stuck.current && wentUp(view, list.scrollRect)) stuck.current = false
      if (stuck.current) toEnd()
      glide()
    })
    // From here on it is the person who moves them.
    const taken = () => {
      pressed.current = null
      moved()
    }
    const select = () => {
      const chosen = getSelection()
      const row = (node: Node | null) => (node instanceof Element ? node : node?.parentElement)?.closest('[data-index]')
      const ends = chosen && !chosen.isCollapsed ? [row(chosen.anchorNode), row(chosen.focusNode)].map((one) => (one && view.contains(one) ? drawnItems.current[Number(one.getAttribute('data-index'))]?.key : undefined)) : []
      selected.current = ends[0] && ends[1] ? [ends[0], ends[1]] : undefined
    }
    document.addEventListener('selectionchange', select)
    view.addEventListener('wheel', taken, { passive: true })
    view.addEventListener('scroll', scrolled, { passive: true })
    view.addEventListener('pointerdown', press)
    // The wheel over the marks beside it scrolls it too.
    window.addEventListener('wheel', act, { passive: true, capture: true })
    window.addEventListener('keydown', key, true)
    for (const one of LETS_GO) window.addEventListener(one, release, true)
    resized.observe(view)
    resized.observe(content.current)
    return () => {
      document.removeEventListener('selectionchange', select)
      measured.delete(session)
      measured.set(session, new Map(list.itemSizeCache))
      if (measured.size > MEASURED) measured.delete(measured.keys().next().value!)
      view.removeEventListener('wheel', taken)
      view.removeEventListener('scroll', scrolled)
      view.removeEventListener('pointerdown', press)
      window.removeEventListener('wheel', act, true)
      window.removeEventListener('keydown', key, true)
      for (const one of LETS_GO) window.removeEventListener(one, release, true)
      resized.disconnect()
    }
  }, [empty, glide, list, session])
  // The older rows are read while the person looks at the last ones, and further as they go up: long before the top.
  useEffect(() => {
    if (from === 0 || failed) return
    const stop = new AbortController()
    readOn(session, stop.signal)
    return () => stop.abort()
  }, [session, from, failed])
  const ahead = useRef<() => void>(undefined)
  const asked = useRef(-1)
  ahead.current = () => {
    if (from === 0 || failed || stuck.current || asked.current === from || (list.scrollOffset ?? 0) > AHEAD) return
    asked.current = from
    void readBack(session, (live) => live.from < from)
  }
  useEffect(() => ahead.current?.(), [from, failed])
  // It opens where the person was, when that row is still there.
  const returned = useRef(false)
  useEffect(() => {
    if (empty || returned.current) return
    returned.current = true
    // Search picked another place.
    if (useWantedMessage.getState().session === session) return
    const was = placeOf(session).transcript
    const index = was ? drawnItems.current.findIndex(({ key }) => key === was.key) : -1
    if (!was || index < 0) return
    stuck.current = false
    // Rows on the way there get their real height as they are drawn, and move it: it goes again until it stays, or the
    // person scrolls.
    const view = scroller.current!
    let [frame, still] = [0, 0]
    let left = 60
    const stop = () => cancelAnimationFrame(frame)
    const step = () => {
      const to = Math.round((list.measurementsCache[index]?.start ?? 0) + was.offset)
      still = Math.abs(view.scrollTop - to) <= 1 ? still + 1 : 0
      if (still === 0) list.scrollToOffset(to)
      if (still < 2 && left-- > 0) frame = requestAnimationFrame(step)
    }
    step()
    view.addEventListener('wheel', stop, { passive: true, once: true })
    view.addEventListener('pointerdown', stop, { once: true })
    return () => {
      stop()
      view.removeEventListener('wheel', stop)
      view.removeEventListener('pointerdown', stop)
    }
  }, [empty, list, session])
  // A message that search found: read back to it, show it, and mark the words for a moment.
  const wanted = useWantedMessage((s) => (s.session === session ? s : undefined))
  useEffect(() => {
    if (!wanted) return
    const { at, later, words } = wanted
    useWantedMessage.setState({ session: undefined, later: undefined })
    void rowAt(session, at, later).then((key) => {
      if (!key) return
      // It opened at its end, and would go back there with the first row that gets its height.
      stuck.current = false
      goTo(session, key, { pattern: patternOf(words.trim()), otherwise: later === undefined ? anyOf(words) : undefined })
      const { target } = useTarget.getState()
      setTimeout(() => useTarget.getState().target === target && mark(null, undefined), MARKED)
    })
  }, [wanted, session])
  // Find, or "jump to a message": open what hides the row, go there, then mark the words once it is in the page.
  const target = useTarget((s) => (s.session === session ? s.target : undefined))
  const at = target ? items.findIndex((item) => item.key === target.key || (item.kind === 'agents' && item.rows.some((row) => row.key === target.key)) || (item.kind === 'steps' && (item.open || item.rows.length === 1) && item.rows.findIndex((row) => row.key === target.key) >= item.from)) : -1
  useEffect(() => {
    if (target !== useTarget.getState().target) return
    if (!target?.key || at >= 0) return
    if (rows.some(({ key }) => key === target.key)) return reveal(session, rows, target.key)
    // It is in a part that is not here yet.
    void readBack(session, (live) => live.rows.some(({ key }) => key === target.key)).then((live) => {
      if (live && target === useTarget.getState().target) reveal(session, live.rows, target.key)
    })
    // Only a new target opens what is closed: the person may close it again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [target])
  const shown = at >= 0
  useEffect(() => {
    // One from before the view was hidden is over.
    if (!shown || target !== useTarget.getState().target) return
    acted.current = performance.now()
    list.scrollToIndex(at, { align: 'center' })
    // A slow computer draws the row, or its words, a moment later.
    let tries = 30
    const timer = setInterval(() => {
      const line = scroller.current?.querySelector(`[data-index="${at}"]`) ?? null
      // A step is a part of its card, which can be taller than the screen.
      const step = line?.querySelector(`[data-step="${CSS.escape(target!.key)}"]`)
      if (step && tries === 30) step.scrollIntoView({ block: 'nearest' })
      const row = step ?? line
      const found = mark(row, target!.pattern, target!.nth) || (tries < 26 && !!target!.otherwise && mark(row, target!.otherwise))
      if (found || !target!.pattern || --tries === 0) clearInterval(timer)
    }, 60)
    return () => clearInterval(timer)
    // Only a new target moves the view, not a new row.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [target, shown, list])
  // The keys that go between the person's messages, and to the two ends.
  useEffect(
    () =>
      onJump(session, (to) => {
        if (to === 'end') return list.scrollToEnd()
        acted.current = performance.now()
        if (to === 'top') {
          if (from > 0) {
            const go = later(session, 'top')
            void readBack(session).then((live) => live && go())
          }
          return list.scrollToIndex(0, { align: 'start' })
        }
        const here = list.scrollOffset ?? 0
        const starts = items.flatMap((item, at) => (item.kind === 'row' && item.row.kind === 'user' && !item.row.from ? [{ at, start: list.getOffsetForIndex(at, 'start')?.[0] ?? 0 }] : []))
        const found = to === 'previous' ? starts.findLast(({ start }) => start < here - 4) : starts.find(({ start }) => start > here + 4)
        if (found) list.scrollToIndex(found.at, { align: 'start' })
        else if (to === 'next') list.scrollToEnd()
        else if (from > 0) {
          const go = later(session, 'previous')
          void readBack(session, (live) => live.rows.some((row) => row.kind === 'user' && !row.from && row.seq! <= from)).then((live) => live && go())
        }
      }),
    [session, list, items, from],
  )
  // A message the person sends brings them to the end, wherever they read.
  const newestRow = rows.at(-1)
  const sent = newestRow?.kind === 'user' && newestRow.sending ? newestRow.key : undefined
  useEffect(() => {
    if (sent) list.scrollToEnd()
  }, [list, sent])

  // They change when a message or an answer comes, and stay the same objects while it streams.
  const before = useMemo(() => marksOf(settled), [settled])
  const next = JSON.stringify(tailOf(rows.slice(settled.length)))
  const marks = useMemo(() => withTail(before, JSON.parse(next) as ReturnType<typeof tailOf>), [before, next])
  // Where each of them is among the items. It runs while an answer streams and on every scroll, so it is looked up once.
  const places = useMemo(() => {
    const index = new Map(items.map((item, n) => [item.key, n]))
    return marks.map((one) => index.get(one.key) ?? 0)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [marks, keyOf])
  const startOf = (at: number) => list.measurementsCache[at]?.start ?? 0
  // The message being read: the last of theirs that starts above the top of the view.
  const read = () => {
    if (atEnd) return marks.length - 1
    const top = (list.scrollOffset ?? 0) + 40
    let low = 0
    let high = places.length - 1
    while (low < high) {
      const middle = Math.ceil((low + high) / 2)
      if (startOf(places[middle]!) <= top) low = middle
      else high = middle - 1
    }
    return low
  }

  const go = useCallback((key: string) => goTo(session, key), [session])
  const toEnd = useCallback(() => list.scrollToEnd({ behavior: travels() ? 'smooth' : 'auto' }), [list])
  const reading = marks.length > 1 ? read() : 0
  // Only once the prompt itself has scrolled out of sight.
  const above = () => startOf(places[reading] ?? 0) < (list.scrollOffset ?? 0) - 24
  const pinned = pinPrompt && !atEnd && !finding && marks.length > 0 && above() ? marks[reading] : undefined
  // Sent, a changed message replaces what is below it.
  const editedAt = edited === undefined ? -1 : items.findIndex((item) => item.kind === 'row' && item.row.kind === 'user' && item.row.seq === edited)
  if (count === 0) return <div className={cn(LANE, 'flex min-h-0 flex-1 items-center justify-center text-sm text-faint')}><Nothing session={session} /></div>
  return (
    <div data-list className="@container relative min-h-0 flex-1">
      <Minimap marks={marks} current={reading} go={go} scroller={scroller} />
      <div ref={scroller} role="log" aria-label="Transcript" tabIndex={-1} onClickCapture={press} className="scroll-y scroll-gutter h-full outline-none [overflow-anchor:none]">
        <div ref={hold} className={cn(LANE, 'relative')}>
          {list.getVirtualItems().map(({ key, index }) => {
            const item = items[index]
            return (
              <div key={key} data-index={index} ref={list.measureElement} className={cn('transition-state absolute inset-x-6 top-0', editedAt >= 0 && index > editedAt && 'opacity-40')} style={{ paddingTop: gapBefore(items[index - 1], item) }}>
                <Line id={String(key)} item={item} session={session} seen={seen} begins={!busy && begins} latest={!busy && index === items.length - 1} showsLast={!item && showsLast} saysWaits={!item && saysWaits} carded={item || last?.kind !== 'steps' || !last.live ? undefined : last.open ? 'open' : 'shut'} />
              </div>
            )
          })}
        </div>
      </div>
      {failed && (
        <div role="status" className={cn(LANE, 'pointer-events-none absolute inset-x-0 top-1 z-10 flex justify-center')}>
          <span className="pointer-events-auto flex items-center gap-1 rounded-md bg-lid pl-3 text-xs text-muted-foreground shadow-pop ring-1 ring-ring-menu">
            Couldn&apos;t load earlier messages
            <Button size="sm" variant="ghost" onClick={() => void readBack(session, (live) => live.from < from)}>
              Try again
            </Button>
          </span>
        </div>
      )}
      {/* The ends fade under the pane's own colour. A mask on the list draws all of it again on every frame. */}
      <div aria-hidden className="pointer-events-none absolute inset-x-0 top-0 h-4 bg-linear-to-b from-fade to-transparent" />
      <div aria-hidden className="pointer-events-none absolute inset-x-0 bottom-0 h-5 bg-linear-to-t from-fade to-transparent" />
      <div ref={under} aria-hidden className="transition-state pointer-events-none absolute inset-x-0 top-0 h-px bg-border opacity-0 data-under:opacity-100" />
      {pinned && (
        <div className={cn(LANE, 'pointer-events-none absolute inset-x-0 top-1 px-6')}>
          <button type="button" title="Go to this prompt" onClick={() => goTo(session, pinned.key)} className="animate-fade pointer-events-auto ml-auto block max-w-[80%] truncate rounded-md bg-lid px-3.5 py-1.5 text-sm text-foreground shadow-pop ring-1 ring-ring-menu">
            {pinned.you}
          </button>
        </div>
      )}
      <Cite session={session} within={scroller} />
      {!atEnd && (
        <ToEnd fresh={fresh} go={toEnd} />
      )}
    </div>
  )
}

/** One line. The list draws on every scroll and every token, and a line only when what it shows changed. */
const Line = memo(
  function Line({ id, item, session, seen, begins, latest, showsLast, saysWaits, carded }: { id: string; item?: Item; session: string; seen: Set<string>; begins: boolean; latest: boolean; showsLast: boolean; saysWaits: boolean; carded?: 'open' | 'shut' }) {
    // The first step of a card comes where "Thinking" stood, and nothing fades in again.
    const [follows] = useState(() => item?.kind === 'steps' && item.live && !seen.has(id) && seen.has(THINKS))
    // The card of the start goes on as that of the first step.
    const [began] = useState(begins)
    const holds = useCallback((on: boolean) => void (on ? seen.add(THINKS) : seen.delete(THINKS)), [seen])
    return (
      <Arrive id={id} seen={seen} still={follows} sent={item?.kind === 'row' && item.row.kind === 'user' && !!item.row.sending}>
        {!item ? (
          begins ? <Suspense fallback={<div className="h-11" />}><StartLine session={session} /></Suspense> : <NowLine session={session} showsLast={showsLast} saysWaits={saysWaits} carded={carded} holds={holds} began={began} />
        ) : (
          item.kind === 'row' ? <RowView row={item.row} session={session} latest={latest} /> : item.kind === 'agents' ? <Suspense><AgentGroup rows={item.rows} session={session} /></Suspense> : <StepsCard session={session} item={item} follows={follows} />
        )}
      </Arrive>
    )
  },
  (was, now) => was.id === now.id && was.session === now.session && was.latest === now.latest && was.seen === now.seen && was.begins === now.begins && was.showsLast === now.showsLast && was.saysWaits === now.saysWaits && was.carded === now.carded && sameItem(was.item, now.item),
)

/** A scroll this long after what the person did is still theirs, in ms: a wheel and a key glide. */
const SCROLLS = 1_500
const LETS_GO = ['pointerup', 'pointercancel', 'pointermove'] as const
/** The height of the view that the list heard of last. */
type Height = { height: number } | null
/** A view that grows is moved up by the browser, by no more than it grew. It tells of that before the list hears of the height. */
const grew = (view: Element, heard: Height) => (heard ? Math.max(0, view.clientHeight - heard.height) : 0)
/** More rows than this do not stay for a selection. */
const SELECTED = 200
/** Older rows are asked for this far from the top, in px: some seconds of the fastest scroll, on a slow line too. */
const AHEAD = 60_000

/** How far the end is, in px. */
const leftIn = (list: { getTotalSize(): number; scrollRect: { height: number } | null; scrollOffset: number | null }) => list.getTotalSize() - (list.scrollRect?.height ?? 0) - (list.scrollOffset ?? 0)

/** What the agent does between two answers. */
const STEPS = new Set<Row['kind']>(['tool', 'thinking'])

export function gapBefore(before: Item | undefined, item: Item | undefined): number {
  const row = item?.kind === 'row' ? item.row : undefined
  const step = (one: Item) => one.kind !== 'row' || STEPS.has(one.row.kind)
  if (!before) return 0
  if (row?.kind === 'end') return 6
  // A message starts a turn, and has more air above it. Under it is the room of its own buttons.
  if (row?.kind === 'user' && !row.midTurn) return 28
  if (before.kind === 'row' && before.row.kind === 'user') return 0
  // The last line, which says what the agent does now, goes with its steps.
  if (!item) return step(before) ? 6 : 14
  if (step(item) && step(before)) return 8
  return 14
}

/** How tall a line will be, before it was on the screen. */
const guessOf = (item: Item | undefined, width: number) => (item?.kind === 'row' ? heightOf(item.row, width) : item?.kind === 'agents' ? 10 + 40 * Math.min(item.rows.length, 5) : item?.kind === 'steps' ? (item.rows.length === 1 && (!item.live || item.rows[0]!.kind === 'thinking') ? 44 : 44 + (item.open ? 9 + 36 * (item.rows.length - item.from) + (item.from ? 28 : 0) : 0)) : 28)

/** In `seen` while the card of a step that has not come is at the end. */
const THINKS = 'thinks'

/** A new row comes in once. A row that scrolls back into the page does not. */
function Arrive({ id, seen, still, sent, children }: { id: string; seen: Set<string>; still: boolean; sent: boolean; children: ReactNode }) {
  const [comes] = useState(() => (still || seen.has(id) ? undefined : sent ? 'animate-sent' : 'animate-arrive'))
  useEffect(() => void seen.add(id), [seen, id])
  return <div className={comes}>{children}</div>
}

export function TranscriptSkeleton() {
  return (
    <div aria-busy className={cn(LANE, 'flex min-h-0 flex-1 flex-col gap-3.5 pt-6')}>
      {[70, 92, 55, 80].map((width) => (
        <Skeleton key={width} width={`${width}%`} />
      ))}
    </div>
  )
}

/** Memoized: the transcript draws on each step of a scroll. */
const ToEnd = memo(function ToEnd({ fresh, go }: { fresh: number; go(): void }) {
  return (
    <div className="animate-pop absolute bottom-2 left-1/2 flex -translate-x-1/2 items-center rounded-full bg-lid shadow-pop ring-1 ring-ring-menu">
      {fresh > 0 && <span className="pl-3 text-xs text-muted-foreground">{fresh} new</span>}
      <IconButton icon={ArrowDown} label="Go to the end" onClick={go} className="rounded-full hover:bg-menu" />
    </div>
  )
})

/** A cloud start's first message is known only where it was sent, until its agent runs. */
function Nothing({ session }: { session: string }) {
  const cloud = useServerOf(session) === 'cloud'
  const row = useSessionRow(session)
  const now = row?.state
  const unread = useLive(session, (s) => (s.phase.kind === 'ended' ? s.phase.error.message : undefined))
  const state = cloud ? now : undefined
  if (cloud && unread)
    return (
      <div role="status" className="flex max-w-96 flex-col items-center gap-2 text-center">
        <span className="text-muted-foreground">Its history didn&apos;t load.</span>
        <span className="text-xs break-words">{unread}</span>
        <Button size="sm" onClick={() => openAgain(session)}>
          Try again
        </Button>
      </div>
    )
  // Each session began with a message, so here nothing kept it.
  if (cloud && (now === 'running' || now === 'stopped') && !row?.busy && row?.kind !== 'chat') return 'Its messages show here once you send one'
  return state === 'starting' ? 'Its message shows here once the agent has started' : state === 'failed' ? 'Its message is on the device it was sent from' : 'Nothing in this session yet'
}
