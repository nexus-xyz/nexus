import { Fragment, Suspense, useContext } from 'react'
import { baseName, type Mention as Named, mentionTokens } from '@/lib/mentionTokens'
import { cn } from '@/lib/cn'
import { navigate } from '@/models/navigation'
import { useArrangement, useSessionRow } from '@/models/sessions'
import { part } from '@/models/registry'
import { HoverCard, Mention, MENTION, MENTION_PRESSES, MentionDot, MentionFileIcon } from '@/ui'
import { FileChip, FileOpener } from '@/ui/Markdown'
import { SessionPeek } from '@/features/sidebar'
import { standing } from './session'

/** A session on another computer is rare in a message: its code comes when one is named. */
const Elsewhere = part(() => import('./Elsewhere').then((m) => m.Elsewhere))

/** The person's words, with each session, file and folder that they named as a pill. */
export function Mentioned({ text }: { text: string }) {
  return mentionTokens(text).map((one, at) => (one.kind === 'text' ? <Fragment key={at}>{one.text}</Fragment> : <Pill key={at} mention={one} />))
}

function Pill({ mention }: { mention: Named }) {
  switch (mention.kind) {
    case 'session':
      return <SessionMention id={mention.id} title={mention.title} />
    case 'folder':
      return (
        <Mention lead={<MentionFileIcon folder />} title={mention.path}>
          {baseName(mention.path)}
        </Mention>
      )
    case 'file':
      return <FileMention path={mention.path} />
  }
}

/** A session that this app knows: its dot says how it stands, the pointer on it shows its card, a click opens it. One on
 *  another computer has its dot and title, and no card: this app has no row of it to show. One it does not know at all
 *  is its title only. */
export function SessionMention({ id, title }: { id: string; title: string }) {
  const row = useSessionRow(id)
  const seenAt = useArrangement((s) => s.seen[id])
  if (!row)
    return (
      <Suspense fallback={title}>
        <Elsewhere id={id} title={title} />
      </Suspense>
    )
  const { mark, tone, state } = standing(row, seenAt)
  return (
    <HoverCard inline className="" card={() => <SessionPeek session={id} state={state} mark={mark} />}>
      <Mention lead={<MentionDot tone={tone} />} aria-label={[title, state].filter(Boolean).join(', ')} onClick={() => navigate('session', { session: id })}>
        {title}
      </Mention>
    </HoverCard>
  )
}

/** A file opens in Files, where there is one. */
function FileMention({ path }: { path: string }) {
  const opens = !!useContext(FileOpener)
  const name = baseName(path)
  if (!opens)
    return (
      <Mention lead={<MentionFileIcon />} title={path}>
        {name}
      </Mention>
    )
  return (
    <FileChip file={{ path }} label={path} className={cn(MENTION, MENTION_PRESSES)}>
      <MentionFileIcon />
      <span className="min-w-0 truncate">{name}</span>
    </FileChip>
  )
}
