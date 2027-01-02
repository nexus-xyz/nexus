import { memo, useState } from 'react'
import { Copy, Ellipsis, MessageSquare, Pencil, Trash2 } from 'lucide-react'
import type { BoardInfo, BoardMessage } from '@shared/rest/board'
import { PersonAvatar } from '@/features/faces'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { cn } from '@/lib/cn'
import { Badge, Button, Dialog, IconButton, Textarea } from '@/ui'
import { LogoMarkSmall } from '@/ui/Logo'
import { Markdown } from '@/ui/Markdown'
import { refresh } from '../board'
import { Attachments } from './Attachments'
import { EMOJI, readable } from '../text'
import { EmojiPicker } from './Emoji'
import { Profile } from './Profile'
import { editable, shifted, stored } from '../mentions'
import { userOf } from '../people'

const time = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' })
const day = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric' })
export const when = (iso: string) => {
  const at = new Date(iso)
  return at.toDateString() === new Date().toDateString() ? time.format(at) : `${day.format(at)}, ${time.format(at)}`
}

const changed = (message: BoardMessage) => Promise.all([refresh('threads', message.channel), refresh('thread', message.re ?? message.id)])

interface Props {
  message: BoardMessage
  info: BoardInfo
  /** Left out inside a thread. */
  onReply?(id: string): void
  replies?: number
  /** The one that a link or a search led to. */
  wanted?: boolean
  /** Only for a reply that the thread service identified. Names and handles can be copied. */
  answer?: boolean
  thinking?: boolean
}

export const Message = memo(function Message({ message, info, onReply, replies = 0, wanted, answer, thinking }: Props) {
  const [editing, setEditing] = useState<string>()
  const [deleting, setDeleting] = useState(false)
  const { author, actor, deleted, text } = message
  const person = info.people.find((one) => one.actor === actor)
  const name = answer ? 'Nexus' : author?.name || person?.name || 'Workspace member'
  const mine = !answer && actor === info.me
  const handle = (of: string) => info.people.find((one) => one.actor === of)?.handle
  const react = (emoji: string) =>
    void call('board.react', { id: message.id, emoji, remove: !!message.reactions[emoji]?.includes(info.me) })
      .then(() => changed(message))
      .catch(failed("Couldn't react"))
  const save = () => {
    const { words, mentions } = editable(text, handle)
    const next = stored(editing!, shifted(words, editing!, mentions)).trim()
    if (next.length > 10_000) return notify('Shorten the message to fit your mentions.')
    setEditing(undefined)
    if (next && next !== text)
      void call('board.edit', { id: message.id, text: next, revision: message.revision })
        .then(() => changed(message))
        .catch(failed("Couldn't save the change"))
  }
  return (
    <article tabIndex={-1} aria-label={`${name}, ${when(message.createdAt)}`} data-message={message.id} aria-current={wanted || undefined} className={cn('group/message relative flex gap-3 rounded-md px-2 py-1.5 hover:bg-hover', wanted && 'bg-selected')}>
      {answer ? (
        <span aria-hidden="true" className="mt-0.5 grid size-7 shrink-0 place-items-center rounded-lg bg-foreground text-background">
          <LogoMarkSmall className="size-5" />
        </span>
      ) : (
        <Profile person={{ actor, name, handle: author?.handle || person?.handle, avatar: author?.avatar, agent: author?.agent }} info={info} twin className="touch mt-0.5 self-start rounded-full">
          <PersonAvatar person={userOf(actor)} name={name} src={author?.avatar} size={28} />
        </Profile>
      )}
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-2">
          {answer ? <span className="text-sm font-semibold">{name}</span> : (
            <Profile person={{ actor, name, handle: author?.handle || person?.handle, avatar: author?.avatar, agent: author?.agent }} info={info} className="min-w-0 truncate rounded-sm text-sm font-semibold hover:underline">
              {name}
            </Profile>
          )}
          {!answer && author?.agent && <Badge>Agent</Badge>}
          <time className="shrink-0 text-xs text-faint">{when(message.createdAt)}</time>
          {!answer && message.edited && !deleted && <span className="text-xs text-faint">edited</span>}
          {/* A finger has nothing to hover with: this shows what can be done with the message. */}
          {!deleted && editing === undefined && <IconButton icon={Ellipsis} label={`More for the message from ${name}`} tooltip={false} size="sm" className="my-[-9px] ml-auto hidden! self-center text-faint finger:inline-flex!" onClick={(event) => event.currentTarget.closest('article')?.focus()} />}
        </div>
        {deleted ? (
          <p className="text-sm text-faint">This message was deleted.</p>
        ) : editing !== undefined ? (
          <div className="flex flex-col gap-1.5 py-1">
            <Textarea
              autoFocus
              aria-label="Edit message"
              value={editing}
              onChange={(e) => setEditing(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Escape') editing !== readable(text, handle) ? e.currentTarget.blur() : setEditing(undefined)
                else if (e.key === 'Enter' && !e.shiftKey) save()
                else return
                e.preventDefault()
              }}
            />
            <div className="flex gap-2">
              <Button size="sm" variant="primary" onClick={save}>
                Save
              </Button>
              <Button size="sm" onClick={() => setEditing(undefined)}>
                Cancel
              </Button>
            </div>
          </div>
        ) : answer && thinking ? (
          <div className="text-base" role="status">
            <span className="shimmer">{text}</span>
          </div>
        ) : (
          <div className="selectable text-base">
            <Markdown text={readable(text, handle, (mention) => `**${mention}**`)} />
          </div>
        )}
        {!deleted && message.attachments.length > 0 && <Attachments files={message.attachments} />}
        {Object.keys(message.reactions).length > 0 && (
          <div className="mt-1 flex flex-wrap gap-1 phone:gap-2">
            {Object.entries(message.reactions).map(([emoji, actors]) => (
              <button key={emoji} type="button" aria-pressed={actors.includes(info.me)} aria-label={`${emoji}, ${actors.length}`} onClick={() => react(emoji)} className={cn('touch transition-state flex h-6 items-center gap-1 rounded-full px-2 text-xs phone:h-8 phone:px-3 ring-1 ring-inset hover:bg-hover', actors.includes(info.me) ? 'bg-selected ring-ring-control-hover' : 'ring-ring-control')}>
                {EMOJI[emoji] ?? `:${emoji}:`}
                <span className="text-muted-foreground">{actors.length}</span>
              </button>
            ))}
          </div>
        )}
        {onReply && replies > 0 && (
          <Button size="sm" variant="ghost" icon={MessageSquare} className="mt-1 -ml-2.5 text-muted-foreground" onClick={() => onReply(message.id)}>
            {replies === 1 ? '1 reply' : `${replies} replies`}
          </Button>
        )}
      </div>
      {!deleted && editing === undefined && (
        <div className="transition-state pointer-events-none absolute -top-2 right-2 flex gap-0.5 rounded-md bg-lid p-0.5 opacity-0 shadow-pop ring-1 ring-ring-menu group-focus-within/message:pointer-events-auto group-focus-within/message:opacity-100 group-hover/message:pointer-events-auto group-hover/message:opacity-100 has-data-[state=open]:pointer-events-auto has-data-[state=open]:opacity-100">
          <EmojiPicker label="React" react onPick={react} />
          <IconButton
            icon={Copy}
            label="Copy message"
            size="sm"
            onClick={() => void navigator.clipboard.writeText(readable(text, handle)).then(() => notify('Copied the message'), failed("Couldn't copy the message"))}
          />
          {onReply && <IconButton icon={MessageSquare} label="Reply in thread" size="sm" onClick={() => onReply(message.id)} />}
          {mine && <IconButton icon={Pencil} label="Edit" size="sm" onClick={() => setEditing(readable(text, handle))} />}
          {mine && <IconButton icon={Trash2} label="Delete" size="sm" onClick={() => setDeleting(true)} />}
        </div>
      )}
      <Dialog
        open={deleting}
        onOpenChange={setDeleting}
        title="Delete this message?"
        description="It is removed for everyone."
        cancel="Cancel"
        footer={
          <Button
            variant="danger"
            onClick={() => {
              setDeleting(false)
              void call('board.delete', { id: message.id, revision: message.revision })
                .then(() => changed(message))
                .catch(failed("Couldn't delete the message"))
            }}
          >
            Delete
          </Button>
        }
      />
    </article>
  )
})
