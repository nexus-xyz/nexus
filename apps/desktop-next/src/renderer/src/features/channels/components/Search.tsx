import { useRef, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import type { BoardInfo, BoardMessage } from '@shared/rest/board'
import { navigate } from '@/models/navigation'
import { scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import { Dialog, SearchField, Segmented } from '@/ui'
import { cn } from '@/lib/cn'
import { readable } from '../text'
import { when } from './Message'

type Filter = 'all' | 'here' | 'mentions' | 'files'
const filters = [
  { value: 'all', label: 'All' }, { value: 'here', label: 'Here' },
  { value: 'mentions', label: 'Mentions' }, { value: 'files', label: 'Files' },
] as const
const previous = scopedStore<{ query: string; filter: Filter }>(() => ({ query: '', filter: 'all' }))

/** The filters apply only to the results the workspace returned. Reopen to resume the last search. */
export function SearchMessages({ info, channel, close }: { info: BoardInfo; channel: string; close(): void }) {
  const [text, setText] = useState(previous.getState().query)
  const [asked, setAsked] = useState(text)
  const [filter, setFilter] = useState<Filter>(previous.getState().filter)
  const [active, select] = useState(0)
  const list = useRef<HTMLDivElement>(null)
  const found = useQuery({ queryKey: ['board', 'search', asked], queryFn: () => call('board.search', { query: asked }), enabled: asked !== '' })
  const person = (actor: string) => info.people.find((one) => one.actor === actor)
  const results = found.data?.filter((item) => !item.deleted && (filter === 'all' || (filter === 'here' && item.channel === channel)
    || (filter === 'mentions' && item.text.includes(`@[${info.me}]`)) || (filter === 'files' && item.attachments.length))) ?? []
  const open = (message: BoardMessage) => {
    close()
    navigate('channel', { channel: message.channel, thread: message.re ?? message.id, message: message.id })
  }
  return (
    <Dialog open full onOpenChange={(show) => !show && close()} title="Search messages">
      <form onSubmit={(event) => {
        event.preventDefault()
        const next = text.trim()
        if (next && next === asked && found.isError) return void found.refetch()
        if (next === asked && results[active]) return open(results[active])
        select(0)
        setAsked(next)
        previous.setState({ query: next, filter })
      }}>
        <SearchField autoFocus aria-label="Search messages" placeholder="Search this workspace" maxLength={256} value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing || !results.length || (event.key !== 'ArrowDown' && event.key !== 'ArrowUp')) return
            event.preventDefault()
            const next = (active + (event.key === 'ArrowDown' ? 1 : -1) + results.length) % results.length
            select(next)
            list.current?.children[next]?.scrollIntoView({ block: 'nearest' })
          }} />
      </form>
      <Segmented<Filter> size="sm" label="Filter results" options={filters} value={filter} onValueChange={(value) => {
        setFilter(value)
        select(0)
        previous.setState({ filter: value })
      }} />
      <div ref={list} aria-live="polite" className="scroll-y flex max-h-80 flex-col gap-px text-sm">
        {!asked ? <p className="text-faint">Press Enter to search.</p>
          : found.isPending ? <p className="text-faint">Searching…</p>
          : found.isError ? <p className="text-destructive">Couldn’t search this workspace. Try again.</p>
          : !results.length ? <p className="text-faint">Nothing matches “{asked}” here.</p>
          : results.map((message, i) => (
            <button key={message.id} type="button" aria-current={i === active || undefined}
              className={cn('transition-state shrink-0 rounded-control px-2 py-1.5 text-left hover:bg-hover focus-visible:-outline-offset-2', i === active && 'bg-selected')}
              onClick={() => open(message)}>
              <span className="block text-xs text-faint">
                {[message.channel.startsWith('dm/') ? 'Direct message' : `#${message.channel}`, message.author?.name ?? person(message.actor)?.name, when(message.createdAt)].filter(Boolean).join(' · ')}
              </span>
              <span className="line-clamp-2">{readable(message.text, (actor) => person(actor)?.handle) || message.attachments[0]?.name}</span>
            </button>
          ))}
      </div>
    </Dialog>
  )
}
