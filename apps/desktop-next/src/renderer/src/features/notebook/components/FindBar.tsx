import { createContext, useEffect, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from 'react'
import { ChevronDown, ChevronUp, X } from 'lucide-react'
import { keyCaps } from '@/models/keys'
import { platform } from '@/services/platform'
import { IconButton, Input } from '@/ui'
import type { Cell } from '../notebook'
import { MAX_QUERY, type Hit, type Matches, type Section } from '../find'
import { findKey } from '../findKey'
import { mark } from '../mark'
import { parts } from '../parts'

export const Current = createContext<Hit | undefined>(undefined)
/** The current match again, when the drawn words have no place for its highlight. */
export const Bare = createContext<Hit | undefined>(undefined)

type Result = Matches & { words: string; cells: readonly Cell[] }

interface Props {
  cells: readonly Cell[]
  scroll: RefObject<HTMLDivElement | null>
  jump(index: number): void
  children: ReactNode
}

export function FindBar({ cells, scroll, jump, children }: Props) {
  const [open, show] = useState<boolean>()
  const [words, type] = useState('')
  const [result, receive] = useState<Result>()
  const [failed, fail] = useState(false)
  const [at, select] = useState(0)
  const [bare, setBare] = useState<Hit>()
  const field = useRef<HTMLInputElement>(null)
  const [ready, setReady] = useState<{ cells: readonly Cell[]; port: Worker }>()
  useEffect(() => {
    if (!open) return
    const port = new Worker(new URL('../find.worker.ts', import.meta.url), { type: 'module' })
    port.onerror = () => fail(true)
    port.onmessage = ({ data }: MessageEvent<Matches & { words: string }>) => {
      receive({ ...data, cells })
      select(0)
      fail(false)
    }
    const source = parts(cells)
    let timer: ReturnType<typeof setTimeout>
    function send() {
      const start = performance.now()
      const batch: Section[] = []
      for (;;) {
        const part = source.next()
        if (part.done) {
          if (batch.length) port.postMessage(batch)
          setReady({ cells, port })
          return
        }
        batch.push(part.value)
        if (batch.length >= 512 || performance.now() - start > 8) break
      }
      port.postMessage(batch)
      timer = setTimeout(send)
    }
    timer = setTimeout(send)
    return () => {
      clearTimeout(timer)
      port.terminate()
      setReady(undefined)
    }
  }, [cells, open])
  const query = open ? words.trim() : ''
  const matches = result?.cells === cells && query === result.words ? result : undefined
  useEffect(() => {
    if (!query || matches || ready?.cells !== cells) return
    const timer = setTimeout(() => ready.port.postMessage(query), 150)
    return () => clearTimeout(timer)
  }, [cells, matches, query, ready])
  const count = matches?.hits.length ?? 0
  const current = matches?.hits[at]
  useEffect(() => {
    if (!current || !matches || !scroll.current) return
    jump(current.cell)
    return mark(scroll.current, matches.hits, current, query, setBare)
  }, [current, matches, scroll, jump, query])

  function close() {
    show(false)
    scroll.current?.focus({ preventScroll: true })
  }
  function step(by: number) {
    if (count) select(n => (n + by + count) % count)
  }
  function keys(event: KeyboardEvent) {
    if (event.nativeEvent.isComposing || event.defaultPrevented || event.altKey) return
    const mod = platform().os === 'mac' ? event.metaKey : event.ctrlKey
    const action = findKey(event.key, mod, event.shiftKey, !!open, event.target === field.current)
    if (action === 'open') {
      show(true)
      field.current?.select()
    } else if (action === 'close') close()
    else if (action) step(action)
    else return
    event.preventDefault()
    event.stopPropagation()
  }
  const status = !query ? '' : failed ? 'Search failed' : !matches ? 'Searching…' : !count ? 'No matches'
    : (at + 1).toLocaleString('en') + ' of ' + count.toLocaleString('en') + (matches.more ? '+' : '')
  const bar = open && (
    <div role="search" className="absolute top-2 right-3 left-3 z-20 ml-auto flex max-w-96 items-center gap-1 rounded-md bg-lid p-1 shadow-pop ring-1 ring-ring-menu">
      <Input ref={field} maxLength={MAX_QUERY} autoFocus type="search" aria-label="Find in this notebook" placeholder="Find in this notebook"
        value={words} onChange={e => type(e.target.value)} onFocus={e => e.currentTarget.select()} className="h-7 min-w-0 flex-1 text-sm" />
      <span role="status" className="shrink-0 px-1 text-center text-xs text-muted-foreground tabular-nums">{status}</span>
      <IconButton size="sm" icon={ChevronUp} label="Previous match" shortcut={keyCaps('Mod+Shift+G')} disabled={!count} onClick={() => step(-1)} />
      <IconButton size="sm" icon={ChevronDown} label="Next match" shortcut={keyCaps('Mod+G')} disabled={!count} onClick={() => step(1)} />
      <IconButton size="sm" icon={X} label="Close find" shortcut={keyCaps('Escape')} onClick={close} />
    </div>
  )
  return (
    <div className={open ? 'relative h-full pt-12' : 'relative h-full'} onKeyDown={keys}>
      {bar}
      <Current.Provider value={current}>
        <Bare.Provider value={bare === current ? bare : undefined}>{children}</Bare.Provider>
      </Current.Provider>
    </div>
  )
}
