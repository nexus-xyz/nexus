import { useSessionRow } from '@/models/sessions'
import { type KeyboardEvent, useEffect, useRef, useState } from 'react'
import { ArrowLeft, ArrowRight, Camera, Globe, Monitor, MoreHorizontal, PictureInPicture2, Plus, Smartphone, SquareDashedMousePointer, SquareTerminal, RotateCw, Undo2, X } from 'lucide-react'
import type { WebState, WebTab } from '@shared/contract'
import { cn } from '@/lib/cn'
import { useBotAt } from '@/models/ide'
import { failed } from '@/models/notices'
import { surface } from '@/models/surface'
import { focusAddress, useAddress, useWeb } from '@/models/web'
import { call } from '@/services/platform'
import { Button, EmptyState, Icon, IconButton, ListRow, Menu, MenuContent, MenuItem, MenuTrigger, Spinner } from '@/ui'
import { AgentBar } from './AgentBar'
import { Page } from './Page'
import { useServers } from './useServers'
import { Console } from './Console'
import { detach, holdHere, openAddress, pickElement, stopPicking, takePicture } from './web'

const act = (work: Promise<unknown>) => void work.catch(failed("The Browser didn't answer"))

/** The Browser of a session: its tabs, its address bar, and the page. */
export function Browser({ session }: { session: string }) {
  const web = useWeb(session)
  const apart = surface === 'browser'
  if (!web) return null
  if (!apart && (web.holder === 'detached' || web.holder === 'elsewhere'))
    return (
      <EmptyState
        className="h-full"
        icon={Globe}
        title={web.holder === 'detached' ? 'The Browser is in its own window' : 'The Browser is in another window'}
        description="Your tabs stay open when you bring it back."
        action={<Button onClick={() => holdHere(session)}>Show it here</Button>}
      />
    )
  return <Open web={web} session={session} apart={apart} />
}

function Open({ web, session, apart }: { web: WebState; session: string; apart: boolean }) {
  const tab = web.tabs.find(({ id }) => id === web.active)
  const page = !!tab?.url && !tab.error
  const [phone, setPhone] = useState(false)
  const [logs, setLogs] = useState(false)
  const [picking, setPicking] = useState(false)
  // A bot's message is words only: a picture has nowhere to go.
  const wordsOnly = useBotAt(session) !== undefined
  // What was typed stays in the field until the page says where it is: `from` is the address it was typed over.
  const [sent, setSent] = useState<{ text: string; from: string }>()
  // Once the page answered, it is over: closing the last tab is then a new tab, not the old address again.
  if (sent && (tab?.error || (tab?.url ?? '') !== sent.from)) setSent(undefined)
  const opening = sent?.text
  const open = (address: string) => {
    setSent({ text: address, from: tab?.url ?? '' })
    return openAddress(session, address).then((opened) => (opened || setSent(undefined), opened))
  }
  const pick = () => {
    if (picking) return stopPicking(session)
    setPicking(true)
    void pickElement(session).finally(() => setPicking(false))
  }
  // Native titles: a tooltip of the app would lie under the website.
  const button = (label: string) => ({ label, title: label, tooltip: false })
  return (
    <div className="flex h-full min-h-0 flex-col">
      {web.tabs.length > 0 && <TabStrip web={web} session={session} />}
      <div className="@container flex h-10 phone:h-12 shrink-0 items-center gap-0.5 border-b border-border px-2">
        <IconButton {...button('Back')} icon={ArrowLeft} disabled={!tab?.back} onClick={() => act(call('app.web.act', { session, act: 'back' }))} />
        <IconButton {...button('Forward')} icon={ArrowRight} disabled={!tab?.forward} onClick={() => act(call('app.web.act', { session, act: 'forward' }))} />
        <IconButton {...button(tab?.loading ? 'Stop loading' : 'Reload')} icon={tab?.loading ? X : RotateCw} disabled={!tab?.url} onClick={() => act(call('app.web.act', { session, act: tab?.loading ? 'stop' : 'reload' }))} />
        <Address key={tab?.id ?? 'none'} url={opening ?? tab?.url ?? ''} onOpen={open} />
        {/* A narrow pane gives the address the room: the rest is one press away. */}
        <div className="flex shrink-0 items-center gap-0.5 @max-[480px]:hidden">
          <IconButton {...button(phone ? 'Desktop width' : 'Phone width')} icon={phone ? Monitor : Smartphone} aria-pressed={phone} onClick={() => setPhone(!phone)} />
          <IconButton {...button(picking ? 'Stop selecting' : 'Select an element for the message')} icon={SquareDashedMousePointer} aria-pressed={picking} className="aria-pressed:bg-selected" disabled={!page || apart} onClick={pick} />
          <IconButton {...button('Console')} icon={SquareTerminal} aria-pressed={logs} className="aria-pressed:bg-selected" disabled={!page} onClick={() => setLogs(!logs)} />
          {!wordsOnly && <IconButton {...button('Add a screenshot to the message')} icon={Camera} disabled={!page || apart} onClick={() => void takePicture(session)} />}
          {apart ? <IconButton {...button('Return to the session')} icon={Undo2} onClick={() => holdHere(session)} /> : <IconButton {...button('Open in its own window')} icon={PictureInPicture2} onClick={() => detach(session)} />}
        </div>
        <Menu>
          <MenuTrigger asChild>
            <IconButton {...button('More for this page')} icon={MoreHorizontal} className="@min-[481px]:hidden" />
          </MenuTrigger>
          <MenuContent align="end">
            <MenuItem icon={phone ? Monitor : Smartphone} onSelect={() => setPhone(!phone)}>
              {phone ? 'Desktop width' : 'Phone width'}
            </MenuItem>
            <MenuItem icon={SquareDashedMousePointer} disabled={!page || apart} onSelect={pick}>
              {picking ? 'Stop selecting' : 'Select an element for the message'}
            </MenuItem>
            {!wordsOnly && (
              <MenuItem icon={Camera} disabled={!page || apart} onSelect={() => void takePicture(session)}>
                Add a screenshot to the message
              </MenuItem>
            )}
            <MenuItem icon={SquareTerminal} disabled={!page} onSelect={() => setLogs(!logs)}>
              Console
            </MenuItem>
            {apart ? (
              <MenuItem icon={Undo2} onSelect={() => holdHere(session)}>
                Return to the session
              </MenuItem>
            ) : (
              <MenuItem icon={PictureInPicture2} onSelect={() => detach(session)}>
                Open in its own window
              </MenuItem>
            )}
          </MenuContent>
        </Menu>
      </div>
      <AgentBar session={session} agent={web.agent} />
      <div className="relative min-h-0 flex-1">
        {!tab?.url && opening ? (
          <div role="status" className="absolute inset-0 flex items-center justify-center gap-2 px-6 text-sm text-muted-foreground">
            <Spinner size={14} />
            <span className="min-w-0 truncate">Opening {opening}</span>
          </div>
        ) : !tab?.url ? (
          <Start session={session} closed={web.closed} onOpen={open} />
        ) : tab.error ? (
          <EmptyState className="h-full" icon={Globe} title="The page didn't open" description={tab.error} action={<Button onClick={() => act(call('app.web.act', { session, act: 'reload' }))}>Try again</Button>} />
        ) : null}
        {/* The page lies over this box: at phone width it is a phone's width, in the middle. */}
        <div className="pointer-events-none absolute inset-y-0 left-1/2 w-full -translate-x-1/2" style={phone ? { maxWidth: PHONE } : undefined}>
          <Page session={session} fills={apart && !phone} shown={page} />
        </div>
      </div>
      {logs && page && <Console session={session} url={tab.url} apart={apart} />}
    </div>
  )
}

/** A common phone's width, in CSS pixels. */
const PHONE = 390

const short = (url: string) => url.replace(/^https?:\/\//, '').replace(/\/$/, '')
const nameOf = (tab: WebTab) => tab.title || (URL.canParse(tab.url) ? new URL(tab.url).host : '') || 'New tab'

function TabStrip({ web, session }: { web: WebState; session: string }) {
  const select = (tab: string) => act(call('app.web.select', { session, tab }))
  const step = (event: KeyboardEvent, at: number) => {
    const by = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
    const next = by && web.tabs[(at + by + web.tabs.length) % web.tabs.length]
    if (!next) return
    event.preventDefault()
    select(next.id)
    ;(event.currentTarget.parentElement?.parentElement?.children[web.tabs.indexOf(next)]?.querySelector('[role=tab]') as HTMLElement | null)?.focus()
  }
  return (
    <div className="flex h-9 phone:h-12 shrink-0 items-center gap-1 border-b border-border px-2">
      <div role="tablist" aria-label="Pages" className="scroll-x flex min-w-0 flex-1 items-center gap-0.5">
        {web.tabs.map((tab, at) => {
          const active = tab.id === web.active
          return (
            <div key={tab.id} className={cn('group transition-state flex h-7 min-w-24 max-w-44 flex-1 items-center gap-1.5 rounded-sm pr-1 text-sm', active ? 'bg-selected text-foreground' : 'text-muted-foreground hover:bg-hover')}>
              <button type="button" role="tab" aria-selected={active} tabIndex={active ? 0 : -1} title={nameOf(tab)} onClick={() => select(tab.id)} onKeyDown={(event) => step(event, at)} className="flex min-w-0 flex-1 items-center gap-1.5 self-stretch rounded-sm pl-2 text-left focus-visible:-outline-offset-2">
                {tab.loading ? <Spinner size={12} /> : <Favicon key={tab.icon} src={tab.icon} />}
                <span className="truncate">{nameOf(tab)}</span>
              </button>
              {tab.agent && <span role="img" title="The agent may use this tab" aria-label="The agent may use this tab" className="size-1.5 shrink-0 rounded-full bg-info" />}
              <IconButton icon={X} size="sm" label={`Close ${nameOf(tab)}`} tooltip={false} className={cn('size-6! -m-[3px] rounded-control border-[3px]', !active && 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 finger:opacity-100')} onClick={() => act(call('app.web.close', { session, tab: tab.id }))} />
            </div>
          )
        })}
      </div>
      <IconButton icon={Plus} label="New tab" title="New tab" tooltip={false} onClick={() => act(call('app.web.newTab', { session }).then(() => focusAddress()))} />
    </div>
  )
}

function Favicon({ src }: { src: string | null }) {
  const [broken, setBroken] = useState(false)
  if (!src || broken) return <Icon icon={Globe} size={12} className="text-icon" />
  return <img src={src} alt="" referrerPolicy="no-referrer" onError={() => setBroken(true)} className="size-3 shrink-0" />
}

function Address({ url, onOpen }: { url: string; onOpen(address: string): Promise<boolean> }) {
  const [typed, setTyped] = useState<string | null>(null)
  const field = useRef<HTMLInputElement>(null)
  const asked = useAddress((s) => s.asked)
  useEffect(() => {
    // The pane and its view may be drawn for the first time, which takes a while on a busy computer.
    if (performance.now() - asked > 3_000) return
    field.current?.focus()
    field.current?.select()
  }, [asked])
  return (
    <input
      ref={field}
      aria-label="Address"
      placeholder="Search or type an address"
      spellCheck={false}
      autoComplete="off"
      value={typed ?? url}
      onFocus={(event) => event.currentTarget.select()}
      onChange={(event) => setTyped(event.target.value)}
      onBlur={() => setTyped(null)}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing) return
        if (event.key === 'Escape') setTyped(null)
        if (event.key !== 'Enter' || !event.currentTarget.value.trim()) return
        const { currentTarget } = event
        void onOpen(currentTarget.value).then((opened) => opened && currentTarget.blur())
      }}
      className="transition-state mx-1 h-7 min-w-0 flex-1 rounded-sm bg-field px-2.5 ring-1 ring-ring-control ring-inset text-sm text-foreground outline-none placeholder:text-faint hover:ring-ring-control-hover focus:shadow-field focus:ring-ring-field"
    />
  )
}

/** A new tab: the servers this session started, and the way back to a closed page. */
function Start({ session, closed, onOpen }: { session: string; closed: number; onOpen(address: string): void }) {
  const servers = useServers(session, true)
  const away = (useSessionRow(session)?.where.kind ?? 'local') !== 'local'
  return (
    <div className="absolute inset-0 flex flex-col items-center justify-center-safe gap-4 overflow-y-auto px-6 py-10">
      <EmptyState className="p-0!" icon={Globe} title="Open a page" description="Sign-ins here are separate from your own browser. The agent can only use a page after you allow it." />
      {away && <p className="max-w-80 text-center text-xs text-muted-foreground">This browser runs on this computer, so it can&apos;t open local servers on the session&apos;s machine.</p>}
      {servers.length > 0 && (
        <section aria-label="Running on this computer" className="w-full max-w-80">
          <h3 className="px-2 pb-1 text-xs text-muted-foreground">Running on this computer</h3>
          {servers.map(({ url, title }) => (
            <ListRow
              key={url}
              onClick={() => onOpen(url)}
              lead={<span className="size-1.5 shrink-0 rounded-full bg-success" />}
              label={title ?? short(url)}
              trailing={title && <span className="shrink-0 text-xs text-muted-foreground">{short(url).slice(0, 28)}</span>}
            />
          ))}
        </section>
      )}
      {closed > 0 && <Button size="sm" variant="ghost" onClick={() => act(call('app.web.act', { session, act: 'reopen' }))}>Reopen the closed tab</Button>}
    </div>
  )
}
