import { type KeyboardEvent, useState } from 'react'
import { ListTree, MoreHorizontal } from 'lucide-react'
import { GETS_STARTED } from '@shared/nexus-agent/words'
import { cn } from '@/lib/cn'
import { splitRefs } from '@/lib/artifactRefs'
import { EntryItems } from '@/features/menus'
import { navigate } from '@/models/navigation'
import { commands } from '@/models/registry'
import { Slot } from '@/models/registry/Slot'
import { usePhone } from '@/models/settings'
import { isStart, liveNow, updateSession, useLive, useProject, useSessionRow, useWhole } from '@/models/sessions'
import { IconButton, Input, Menu, MenuContent, MenuItem, MenuSeparator, MenuSub, MenuTrigger, ViewBar } from '@/ui'
import { splitSent } from '../sent'
import { goTo } from '../find'
import { useRenaming } from '../renaming'

export function SessionHeader({ session }: { session: string }) {
  const row = useSessionRow(session)
  const project = useProject(row?.project)
  const parent = useSessionRow(row?.parent ?? undefined)
  const offline = useLive(session, (s) => s.loaded && s.phase.kind === 'catchingUp')
  const renaming = useRenaming((s) => s === session)
  // No server knows it yet: there is nothing to do with it.
  const begins = isStart(session)
  const phone = usePhone()
  if (!row) return <ViewBar />
  const tag = row.archived ? 'Archived' : row.listing?.snoozedUntil ? 'Snoozed' : row.listing?.settled ? 'Done' : undefined
  return (
    // On a phone it is one row, and what the bar has no room for is in the menu.
    // In another narrow bar, keep the tools beside the window buttons and give the title the row below.
    <ViewBar className="@container h-auto flex-wrap gap-y-0">
      <div className={cn('flex h-bar min-w-0 flex-1 items-center gap-2 text-sm', !begins && '@max-[400px]:order-last @max-[400px]:-ml-(--bar-lead,0px) @max-[400px]:basis-[calc(100%+var(--bar-lead,0px))] phone:order-none! phone:ml-0! phone:min-w-24 phone:basis-24! phone:gap-0')}>
        {project && (
          <>
            <span className="max-w-[30%] shrink-0 truncate text-muted-foreground @max-[480px]:hidden">{project.name}</span>
            <span className="text-faint @max-[480px]:hidden">/</span>
          </>
        )}
        {parent && (
          <>
            <button type="button" className="focus-ring min-w-0 max-w-60 truncate rounded-sm text-muted-foreground hover:text-foreground" onClick={() => navigate('session', { session: parent.id })}>
              {parent.title}
            </button>
            <span className="text-faint">/</span>
          </>
        )}
        {renaming ? (
          <Title session={session} title={row.title} />
        ) : (
          <h1 className="min-w-0 truncate font-medium text-foreground" title={row.title} onDoubleClick={() => !begins && useRenaming.setState(session, true)}>
            {row.title}
          </h1>
        )}
        {!begins && <Menu>
          <MenuTrigger asChild>
            <IconButton icon={MoreHorizontal} label="Session options" tooltip={false} />
          </MenuTrigger>
          <MenuContent>
            {phone && <Tools session={session} />}
            <EntryItems menu="session" about={{ session }} />
          </MenuContent>
        </Menu>}
        {tag && <span className="shrink-0 rounded-sm bg-well px-1.5 py-0.5 text-xs text-muted-foreground">{tag}</span>}
        {offline && (
          <span role="status" className="animate-fade-late shrink-0 text-xs text-muted-foreground">
            Reconnecting…
          </span>
        )}
      </div>
      <div className="ml-auto flex min-h-bar shrink-0 items-center gap-1 empty:hidden @max-[400px]:w-full @max-[400px]:flex-wrap @max-[400px]:justify-end phone:w-auto!">
        {!begins && <Jump session={session} />}
        {!begins && <Slot name="session.header" session={session} />}
      </div>
    </ViewBar>
  )
}

/** What a wider bar has as buttons. */
function Tools({ session }: { session: string }) {
  return (
    <>
      {['ide.toggle', 'terminal.toggle'].map((id) => {
        const command = commands.get(id)
        return command && command.when?.() !== false && <MenuItem key={id} icon={command.icon} movesFocus onSelect={command.run}>{command.label}</MenuItem>
      })}
      <MenuSub icon={ListTree} label="Jump to a message">
        <Messages session={session} />
      </MenuSub>
      <MenuSeparator />
    </>
  )
}

/** The person's messages, to go to one. */
function Jump({ session }: { session: string }) {
  const [open, setOpen] = useState(false)
  return (
    <Menu open={open} onOpenChange={setOpen}>
      <MenuTrigger asChild>
        {/* Very narrow, the title needs the room more: Ctrl+F still finds a message. */}
        <IconButton icon={ListTree} label="Jump to a message" className="@max-[400px]:hidden" />
      </MenuTrigger>
      <MenuContent align="end" className="max-w-80">{open && <Messages session={session} />}</MenuContent>
    </Menu>
  )
}

function messageLabel(text: string) {
  const sent = splitSent(text)
  const { body, refs } = splitRefs(sent.text)
  return body.split('\n', 1)[0] || sent.files[0]?.name || refs[0]?.title || 'Attachments'
}

/** Read only while the menu is open, so a streaming answer does not draw the header. */
function Messages({ session }: { session: string }) {
  const whole = useWhole(session)
  const mine = (liveNow(session)?.rows ?? []).filter((row) => row.kind === 'user').filter((row) => !row.from && row.finds !== GETS_STARTED)
  if (mine.length === 0 && whole === 'whole') return <MenuItem disabled>No messages yet</MenuItem>
  return (
    <>
      {whole !== 'whole' && <MenuItem disabled>{whole === 'failed' ? "Couldn't load earlier messages" : 'Loading earlier messages…'}</MenuItem>}
      {mine.map((row) => (
        <MenuItem key={row.key} onSelect={() => goTo(session, row.key)}>
          {messageLabel(row.text)}
        </MenuItem>
      ))}
    </>
  )
}

export function Title({ session, title, label = 'Session title' }: { session: string; title: string; label?: string }) {
  const [text, setText] = useState(title)
  const close = () => useRenaming.setState(null, true)
  const save = () => {
    close()
    if (text.trim() && text.trim() !== title) void updateSession(session, { title: text.trim() })
  }
  const press = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return
    if (e.key === 'Enter') save()
    else if (e.key === 'Escape') close()
    else return
    e.preventDefault()
  }
  return <Input autoFocus aria-label={label} value={text} onChange={(e) => setText(e.target.value)} onFocus={(e) => e.target.select()} onBlur={save} onKeyDown={press} className="h-7 max-w-80 text-sm" />
}
