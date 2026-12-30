import { useQuery } from '@tanstack/react-query'
import { type KeyboardEvent, useRef, useState } from 'react'
import { MoreHorizontal, ScrollText, Square, SquareTerminal, Trash2, X } from 'lucide-react'
import { showHidden } from '@shared/links'
import type { Terminal, TerminalChange } from '@shared/nexus-kit/protocol/types'
import { TerminalScreen } from '@/features/terminal'
import { failed, notify } from '@/models/notices'
import { type CommandTab, commandsIn, statusOf, useEdits } from '@/models/workbench/commands'
import { useNavigation } from '@/models/navigation'
import { openTool } from '@/models/pane'
import { sessionOf } from '@/models/sessions'
import { offers, sayError } from '@/models/workbench/server'
import { changeTerminal, closeTerminal, isOpen, newGroup, readTerminals, useTerminals } from '@/models/workbench/terminals'
import { age } from '@/lib/format'
import { now } from '@/services/core'
import { cn } from '@/lib/cn'
import { Badge, Button, Chevron, Dialog, EmptyState, IconButton, Input, Menu, MenuContent, MenuItem, MenuTrigger, SearchField, Skeleton, Tabs, TabsList, TabsTrigger } from '@/ui'
import { RequestActions, RequestText } from './Request'
import { Saved } from './Saved'
import { inSession } from '@/models/change'

const TABS: Record<CommandTab, { label: string; empty: string }> = {
  active: { label: 'Active', empty: 'Commands the agent is waiting for, and requests that need your input.' },
  background: { label: 'Background', empty: "Commands that keep running, such as a dev server. The agent doesn't wait for them." },
  history: { label: 'History', empty: 'Commands that finished, failed, stopped or were declined.' },
}

/** What the agent runs in shared shells, with its output, and the project's saved commands. */
export function Commands({ session }: { session: string }) {
  if (!offers(session, 'terminals'))
    return <EmptyState className="h-full" icon={ScrollText} title="No commands here" description="To see commands here, update Nexus on the computer that runs this session." />
  return <List session={session} />
}

function List({ session }: { session: string }) {
  const list = useTerminals(session)
  const [tab, setTab] = useState<CommandTab>('active')
  const [query, setQuery] = useState('')
  const [opened, setOpened] = useState<Record<string, boolean>>({})
  const all = list.data ?? []
  const needle = query.trim().toLowerCase()
  const matching = (id: CommandTab) => commandsIn(all, id).filter((t) => !needle || `${t.title}\n${t.command ?? ''}\n${t.folder ?? ''}\n${statusOf(t).word}`.toLowerCase().includes(needle))
  const rows = matching(tab)
  const place = JSON.stringify(rows.map((one) => [one.id, opened[one.id]]))
  const elsewhere = needle && !rows.length ? (Object.keys(TABS) as CommandTab[]).find((id) => matching(id).length) : undefined
  const declined = tab === 'history' ? rows.filter((t) => t.state === 'declined') : []
  const [asking, setAsking] = useState(false)
  // A detached window has no side pane to show a new shell in.
  const inPane = useNavigation((s) => sessionOf(s.route)) === session
  const newShell = inPane
    ? () => {
        openTool(session, 'terminal')
        void newGroup(session).catch(failed("The terminal didn't start"))
      }
    : undefined
  const search = useRef<HTMLInputElement>(null)
  const listBox = useRef<HTMLDivElement>(null)

  const removeDeclined = async () => {
    setAsking(false)
    const ids = declined.map(({ id }) => id)
    const results = await Promise.allSettled(ids.map((id) => closeTerminal(session, id)))
    const gone = ids.filter((_, at) => results[at]!.status === 'fulfilled')
    if (gone.length !== ids.length) failed("Couldn't remove every command")(new Error('Some are still there.'))
    if (!gone.length) return
    notify(`${gone.length} ${gone.length === 1 ? 'command' : 'commands'} removed`, {
      action: {
        label: 'Undo',
        run: () =>
          void Promise.all(gone.map((id) => changeTerminal(session, id, { kind: 'restore' })))
            .then(() => readTerminals(session))
            .catch(failed("Couldn't restore the commands")),
      },
    })
  }

  // Up and Down go through the rows, "/" to the search; Escape clears it, then leaves it, then closes the row.
  const keys = (event: KeyboardEvent<HTMLDivElement>) => {
    const target = event.target as HTMLElement
    if (target.closest('.xterm, [role=menu], [role=dialog]')) return
    const typing = target.closest('input, textarea')
    const take = () => (event.preventDefault(), event.stopPropagation())
    if (event.key === '/' && !typing) {
      take()
      search.current?.focus()
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      const all = [...(listBox.current?.querySelectorAll<HTMLElement>('[data-row]') ?? [])]
      if (!all.length || (typing && typing !== search.current)) return
      take()
      const at = all.indexOf(target)
      const next = at < 0 ? (event.key === 'ArrowDown' ? 0 : all.length - 1) : (at + (event.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length
      all[next]!.focus()
    } else if (event.key === 'Escape') {
      const row = target.closest('li')?.querySelector<HTMLElement>('[data-row]')
      if (query) {
        take()
        setQuery('')
      } else if (target === search.current) {
        take()
        listBox.current?.querySelector<HTMLElement>('[data-row]')?.focus()
      } else if (row?.getAttribute('aria-expanded') === 'true') {
        take()
        row.click()
      }
    }
  }

  return (
    <div className="flex h-full min-h-0 flex-col" onKeyDown={keys}>
      <Saved session={session} />
      <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-border px-2 py-1">
        <Tabs value={tab} onValueChange={(next) => setTab(next as CommandTab)}>
          <TabsList className="bg-transparent">
            {(Object.keys(TABS) as CommandTab[]).map((id) => {
              const count = commandsIn(all, id).length
              return (
                <TabsTrigger key={id} value={id}>
                  {TABS[id].label}
                  {id !== 'history' && count > 0 && <span className="ml-1 text-muted-foreground">{count}</span>}
                </TabsTrigger>
              )
            })}
          </TabsList>
        </Tabs>
        <div className="flex min-w-32 flex-1 items-center gap-1">
          <SearchField ref={search} aria-label="Search commands" placeholder="Search" value={query} onChange={(e) => setQuery(e.target.value)} className="h-7 min-w-0 flex-1" />
          {query && <IconButton size="sm" icon={X} label="Clear search" onClick={() => setQuery('')} />}
          {newShell && <IconButton size="sm" icon={SquareTerminal} label="New terminal" onClick={newShell} />}
        </div>
      </div>
      {declined.length > 0 && (
        <div className="flex shrink-0 justify-end border-b border-border px-2 py-1">
          <Button size="sm" variant="ghost" icon={Trash2} onClick={() => setAsking(true)}>
            Delete declined
          </Button>
        </div>
      )}
      <div ref={listBox} className="scroll-y min-h-0 flex-1 overflow-y-auto">
        {list.isPending ? (
          <div className="flex flex-col gap-3 p-3" aria-busy aria-label="Loading the commands">
            <Skeleton width="60%" />
            <Skeleton width="45%" />
          </div>
        ) : list.error ? (
          <EmptyState title="Couldn't load the commands" description={sayError(list.error)} action={<Button onClick={() => void list.refetch()}>Try again</Button>} />
        ) : !rows.length ? (
          <EmptyState
            icon={ScrollText}
            title={needle ? `No command matches “${query.trim()}”` : tab === 'history' ? 'No command history' : tab === 'background' ? 'No background commands' : 'No commands running'}
            description={needle ? undefined : TABS[tab].empty}
            action={
              elsewhere ? <Button onClick={() => setTab(elsewhere)}>Show in {TABS[elsewhere].label}</Button> : !needle && tab === 'active' && newShell ? <Button onClick={newShell}>Open a terminal</Button> : undefined
            }
          />
        ) : (
          <ul>
            {rows.map((one) => (
              <Command
                key={one.id}
                session={session}
                command={one}
                place={place}
                // What waits on the person is open already.
                open={opened[one.id] ?? one.state === 'awaitingUser'}
                onToggle={(open) => setOpened({ ...opened, [one.id]: open })}
              />
            ))}
          </ul>
        )}
      </div>
      {asking && (
        <Dialog
          open
          onOpenChange={() => setAsking(false)}
          title={`Delete ${declined.length} declined ${declined.length === 1 ? 'command' : 'commands'}?`}
          description="Other commands stay in History. The agent's permissions don't change."
          footer={
            <>
              <Button onClick={() => setAsking(false)}>
                Cancel
              </Button>
              <Button variant="danger" onClick={() => void removeDeclined()}>
                Delete
              </Button>
            </>
          }
        />
      )}
    </div>
  )
}

/** What a command's state leaves unsaid. */
function notes({ record, bypass, bypassCode, background, state }: Terminal): string[] {
  const said: string[] = []
  if (bypass) said.push(`Run by the agent outside the Nexus terminal (${bypassCode ?? 'native'}): ${bypass}`, "See the conversation for its output. Nexus didn't run it again.")
  else if (record) said.push("The output isn't available: the agent ran this with its own tools, or the computer has restarted.")
  if (background && state === 'running') said.push("This keeps running. The agent doesn't wait for it.")
  if (state === 'lost') said.push("Nexus couldn't tell if this command finished. Check what it changed before you run it again.")
  if (state === 'declined') said.push('Declined, so it never ran. Deleting it only removes it from the history.')
  return said
}

function Command({ session, command, open, place, onToggle }: { session: string; command: Terminal; open: boolean; place: string; onToggle(open: boolean): void }) {
  const [renaming, setRenaming] = useState<string>()
  const returnFocus = useRef(false)
  const status = statusOf(command)
  const running = command.state === 'running'
  const waits = command.state === 'awaitingUser'
  const edit = useEdits((s) => (waits ? s[command.id] : undefined))
  const title = showHidden(edit ?? (command.title || command.command || ''))
  const change = (next: TerminalChange) => changeTerminal(session, command.id, next).catch(failed("That didn't work"))
  const remove = async () => {
    try {
      await closeTerminal(session, command.id)
      notify('Command removed', {
        action: {
          label: 'Undo',
          run: () =>
            void changeTerminal(session, command.id, { kind: 'restore' })
              .then(() => readTerminals(session))
              .catch(failed("Couldn't restore the command")),
        },
      })
    } catch (error) {
      failed("Couldn't remove the command")(error)
    }
  }
  const save = () => {
    if (renaming?.trim() && renaming.trim() !== command.title) void change({ kind: 'rename', title: renaming.trim() })
    setRenaming(undefined)
  }

  return (
    <li className="border-b border-border">
      <div className="group flex flex-wrap items-center gap-2 px-2 py-1.5">
        {renaming !== undefined ? (
          <Input
            autoFocus
            aria-label="Command name"
            maxLength={48}
            value={renaming}
            onFocus={(e) => e.target.select()}
            onChange={(e) => setRenaming(e.target.value)}
            onBlur={save}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing || (e.key !== 'Enter' && e.key !== 'Escape')) return
              e.preventDefault()
              e.stopPropagation()
              returnFocus.current = true
              if (e.key === 'Enter') save()
              else setRenaming(undefined)
            }}
            className="h-7 min-w-32 flex-1 text-sm"
          />
        ) : (
          <button
            ref={(button) => {
              if (!button || !returnFocus.current) return
              returnFocus.current = false
              button.focus()
            }}
            type="button"
            data-row
            aria-expanded={open}
            onClick={() => onToggle(!open)}
            className="flex min-w-32 flex-1 items-center gap-1.5 text-left"
          >
            <Chevron open={open} className="text-faint" />
            <span className={cn('min-w-0 flex-1 truncate text-sm', !command.title && 'font-mono')} title={showHidden(edit ?? command.command ?? command.title ?? '')}>
              {title}
            </span>
          </button>
        )}
        {command.private && <Badge>Hidden from agent</Badge>}
        <div className="ml-auto flex items-center gap-2">
          <Badge tone={status.tone}>{status.word}</Badge>
          <span className="shrink-0 text-xs text-faint">{age(Date.parse(command.createdAt), now())}</span>
          {!running && !waits && <IconButton size="sm" icon={Trash2} label="Delete from command history" onClick={() => void remove()} className="opacity-0 group-hover:opacity-100 focus-visible:opacity-100 [@media(hover:none)]:opacity-100" />}
          {running && !command.record && <IconButton size="sm" icon={Square} label="Stop" disabled={!!command.stopping} onClick={() => void change({ kind: 'stop' })} />}
          <Menu>
            <MenuTrigger asChild>
              <IconButton size="sm" icon={MoreHorizontal} label={`More for ${title}`} tooltip={false} />
            </MenuTrigger>
            <MenuContent align="end">
              {running && !command.record && <MenuItem onSelect={() => void change({ kind: 'background', on: !command.background })}>{command.background ? 'Move to Active' : 'Move to Background'}</MenuItem>}
              {!command.record && !waits && <MenuItem onSelect={() => void change(command.private ? { kind: 'share' } : { kind: 'hide' })}>{command.private ? 'Share with the agent' : 'Hide from the agent'}</MenuItem>}
              <MenuItem movesFocus onSelect={() => setRenaming(command.title)}>
                Rename
              </MenuItem>
              {command.command && <MenuItem onSelect={() => void navigator.clipboard.writeText(command.command!).then(() => notify('Command copied.'), failed("Couldn't copy"))}>Copy command</MenuItem>}
              {!running && !waits && (
                <MenuItem destructive onSelect={() => void remove()}>
                  Remove
                </MenuItem>
              )}
            </MenuContent>
          </Menu>
        </div>
      </div>
      {open && (
        <div className="flex flex-col gap-2 px-3 pb-2">
          {command.reason && <p className="text-xs text-muted-foreground">{showHidden(command.reason)}</p>}
          {waits ? <RequestText command={command} /> : <pre className="selectable max-h-24 overflow-auto rounded-md bg-well px-2 py-1.5 font-mono text-xs wrap-anywhere whitespace-pre-wrap">{showHidden(command.command ?? '')}</pre>}
          {command.folder && <p className="truncate text-xs text-muted-foreground">in {showHidden(command.folder)}</p>}
          {notes(command).map((note) => (
            <p key={note} className="text-xs text-muted-foreground">
              {note}
            </p>
          ))}
          {!!command.agentInputs && <AgentInputs session={session} terminal={command.id} count={command.agentInputs} />}
          {waits && <RequestActions session={session} command={command} open place={place} />}
          {command.state === 'declined' && (
            <Button size="sm" className="self-start" onClick={() => void change({ kind: 'askAgain' })}>
              Review again
            </Button>
          )}
          {running && command.driver === 'agent' && !command.record && (
            <Button size="sm" className="self-start" onClick={() => void change({ kind: 'take' })}>
              Use shell
            </Button>
          )}
          {running && command.driver === 'person' && !command.record && (
            <Button size="sm" className="self-start" onClick={() => void change({ kind: 'return' })}>
              Give control back to the agent
            </Button>
          )}
          {!command.record && !waits && command.state !== 'declined' && (
            <div className="flex h-60 overflow-hidden rounded-md border border-border">
              <TerminalScreen session={session} terminal={command.id} readOnly={!isOpen(command) || command.driver !== 'person'} />
            </div>
          )}
        </div>
      )}
    </li>
  )
}

/** What the agent typed into the command, folded. The text comes when it is opened. */
function AgentInputs({ session, terminal, count }: { session: string; terminal: string; count: number }) {
  const [shown, setShown] = useState(false)
  const read = useQuery({ queryKey: ['session', session, 'inputs', terminal, count], queryFn: () => inSession(session, 'listAgentInputs', { terminal }), enabled: shown, retry: false })
  return (
    <div>
      <button type="button" aria-expanded={shown} onClick={() => setShown(!shown)} className="focus-ring transition-state rounded-sm text-xs text-muted-foreground hover:text-foreground">
        The agent typed {count === 1 ? '1 input' : `${count} inputs`} · {shown ? 'Hide' : 'Show'}
      </button>
      {shown && (
        <div className="mt-1 flex flex-col gap-1">
          {read.isPending && <Skeleton className="h-6" />}
          {read.error && <p className="text-xs text-destructive">{sayError(read.error)}</p>}
          {read.data?.truncated && <p className="text-xs text-faint">Earlier inputs aren&apos;t saved.</p>}
          {read.data?.inputs.map((input, at) => (
            <pre key={at} className="selectable overflow-x-auto rounded-md bg-well px-2 py-1 font-mono text-xs">
              {input.text}
            </pre>
          ))}
        </div>
      )}
    </div>
  )
}
