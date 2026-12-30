import { useEffect, useEffectEvent, useRef, useState } from 'react'
import { cn } from '@/lib/cn'
import { call } from '@/services/platform'
import { usePageCalls } from '../calls/usePageCalls'
import { type FrameWatch, watchFrame } from '../frameWatch'
import { Waiting } from '../PageFrame'

/** The page loads anew for each change, so not more often than this. */
const LEAST = 1_000

/**
 * The page as readers see it now, with what is typed. `news` counts the changes. The next one loads behind the one that
 * shows and takes its place when it is there.
 */
export function LivePage({ page, title, news }: { page: string; title: string; news: number }) {
  const [frames, setFrames] = useState<{ n: number; url: string }[]>([])
  const [shown, setShown] = useState<number>()
  const has = useRef(-1)
  const at = useRef(0)
  const busy = useRef(false)
  const load = useEffectEvent(async () => {
    if (busy.current || has.current === news) return
    busy.current = true
    has.current = news
    at.current = Date.now()
    const answer = await call('library.frame', { kind: 'page', id: page, live: true }).catch(() => undefined)
    if (!answer || !/^(https|data):/.test(answer.url)) return void (busy.current = false)
    setFrames((all) => [...all.slice(-1), { n: (all.at(-1)?.n ?? 0) + 1, url: answer.url }])
  })
  // A frame that never came must not keep the next one away.
  const [free, setFree] = useState(0)
  const done = (n: number, here: boolean) => {
    busy.current = false
    if (here) {
      setShown(n)
      setFrames((all) => all.filter((one) => one.n >= n))
    }
    setFree((was) => was + 1)
  }
  useEffect(() => {
    const timer = setTimeout(() => void load(), Math.max(0, at.current + LEAST - Date.now()))
    return () => clearTimeout(timer)
  }, [news, free])
  return (
    <div className="relative h-full overflow-clip bg-paper">
      {frames.map(({ n, url }) => (
        <Frame key={n} page={page} url={url} title={title} shown={n === shown} onDone={(here) => done(n, here)} />
      ))}
      {shown === undefined && (
        <div className="absolute inset-0 bg-cover">
          <Waiting />
        </div>
      )}
    </div>
  )
}

function Frame({ page, url, title, shown, onDone }: { page: string; url: string; title: string; shown: boolean; onDone(here: boolean): void }) {
  const frame = useRef<HTMLIFrameElement>(null)
  const watch = useRef<FrameWatch>(undefined)
  // It can read, and neither pay nor save: it loads again as the person types.
  const calls = usePageCalls(frame, { id: page, preview: true })
  const done = useEffectEvent(onDone)
  const heard = useEffectEvent((said: unknown) => void (watch.current?.heard(said) || calls.hear(said)))
  useEffect(() => {
    const mine = watchFrame({ here: () => done(true), lost: () => done(false) })
    watch.current = mine
    const hear = (event: MessageEvent) => event.source && event.source === frame.current?.contentWindow && heard(event.data)
    window.addEventListener('message', hear)
    return () => (window.removeEventListener('message', hear), mine.end())
  }, [])
  // As in PageFrame: no way to this window.
  return <iframe ref={frame} title={title} src={url} sandbox="allow-scripts allow-popups allow-popups-to-escape-sandbox" referrerPolicy="no-referrer" onLoad={() => watch.current?.loaded()} aria-hidden={!shown} tabIndex={shown ? undefined : -1} className={cn('absolute inset-0 h-full w-full border-0 bg-paper', !shown && 'pointer-events-none opacity-0')} />
}
