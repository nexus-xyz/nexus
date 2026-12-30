import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import type { BoardInfo } from '@shared/rest/board'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Dialog, SearchField } from '@/ui'
import { readable } from '../text'
import { when } from './Message'

/** Search this workspace's messages, and open the thread of one. */
export function SearchMessages({ info, close }: { info: BoardInfo; close(): void }) {
  const [text, setText] = useState('')
  const [asked, setAsked] = useState('')
  const found = useQuery({ queryKey: ['board', 'search', asked], queryFn: () => call('board.search', { query: asked }), enabled: asked !== '' })
  const person = (actor: string) => info.people.find((one) => one.actor === actor)
  return (
    <Dialog open onOpenChange={(open) => !open && close()} title="Search messages">
      <form
        onSubmit={(e) => {
          e.preventDefault()
          const next = text.trim()
          if (next && next === asked && found.isError) void found.refetch()
          else setAsked(next)
        }}
      >
        <SearchField autoFocus aria-label="Search messages" placeholder="Search this workspace" maxLength={256} value={text} onChange={(e) => setText(e.target.value)} />
      </form>
      <div aria-live="polite" className="scroll-y flex max-h-80 flex-col gap-px text-sm">
        {asked === '' ? (
          <p className="text-faint">Press Enter to search.</p>
        ) : found.isPending ? (
          <p className="text-faint">Searching…</p>
        ) : found.isError ? (
          <p className="text-destructive">Couldn&apos;t search this workspace. Try again.</p>
        ) : found.data.length === 0 ? (
          <p className="text-faint">Nothing matches “{asked}”.</p>
        ) : (
          found.data.map((message) => (
            <button
              key={message.id}
              type="button"
              className="transition-state rounded-control px-2 py-1.5 text-left hover:bg-hover"
              onClick={() => {
                close()
                navigate('channel', { channel: message.channel, thread: message.re ?? message.id, message: message.id })
              }}
            >
              <span className="block text-xs text-faint">
                {[message.channel.startsWith('dm/') ? 'Direct message' : `#${message.channel}`, message.author?.name ?? person(message.actor)?.name, when(message.createdAt)].filter(Boolean).join(' · ')}
              </span>
              <span className="line-clamp-2">{readable(message.text, (actor) => person(actor)?.handle)}</span>
            </button>
          ))
        )}
      </div>
    </Dialog>
  )
}
