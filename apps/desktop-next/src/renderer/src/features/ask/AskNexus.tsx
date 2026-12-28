import { useEffect, useRef, useState } from 'react'
import { ChevronDown, Maximize2, MessageSquareShare, MoreHorizontal, Settings, SquarePen, X } from 'lucide-react'
import { ModelChip, useStartWithoutProject } from '@/features/no-project'
import { Composer } from '@/features/composer'
import { SessionView } from '@/features/session'
import { useAccount } from '@/models/account'
import { writeDraft } from '@/models/drafts'
import { keyCaps, keysOf } from '@/models/keys'
import { pathOf, useNavigation } from '@/models/navigation'
import { failed } from '@/models/notices'
import { orgMeta, orgName, pickOrg, useOrgs, useStayPinned } from '@/models/orgs'
import { useScopeEpoch } from '@/models/scope'
import { useSessionRow } from '@/models/sessions'
import { call, platform } from '@/services/platform'
import { useShown } from './shown'
import { Button, EmptyState, Icon, IconButton, LogoMarkSmall, Menu, MenuCheckItem, MenuContent, MenuItem, MenuTrigger, Spinner } from '@/ui'
import { windowCameUp } from '@/ui/aim'

const DRAFT = 'ask'
const IDEAS = ['Help me think through a problem', 'Rewrite this message for Slack', 'Explain a topic to me']

const close = () => void call('app.desktop.closePanel')
const openInApp = (path: string) => void call('app.desktop.openInApp', { path }).catch(failed("Couldn't open the app's window"))
const pathTo = (session: string) => `/session/${encodeURIComponent(session)}`
/** A menu, a dialog, a word list or a dictation takes Escape first. */
const busyWithEscape = () => !!document.querySelector('[role="menu"], [role="dialog"], [role="alertdialog"], [role="listbox"], [data-listening]')

/** The small window on the global shortcut: one session, over whatever the person works in (`?surface=panel`). */
export function AskNexus() {
  const auth = useAccount((s) => s.auth)
  const epoch = useScopeEpoch()
  const [chat, setChat] = useState<string | null>(null)
  const now = useRef(chat)
  useEffect(() => void (now.current = chat), [chat])
  // What it shows is on screen: no notification of it meanwhile.
  useEffect(() => {
    if (!platform().has.desktop) return
    const say = () => void call('app.desktop.showing', { session: now.current })
    say()
    window.addEventListener('focus', say)
    return () => window.removeEventListener('focus', say)
  }, [chat])

  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      if (event.isComposing) return
      const keys = keysOf(event)
      const act = keys === 'Escape' && !busyWithEscape() ? close : keys === 'Mod+Enter' ? () => openInApp(now.current ? pathTo(now.current) : '/') : keys === 'Mod+N' ? () => setChat(null) : keys === 'Mod+,' ? () => openInApp('/settings') : null
      if (!act) return
      event.preventDefault()
      event.stopPropagation()
      act()
    }
    // Before the composer and the chat hear of it: Escape closes the window, and the answer goes on.
    window.addEventListener('keydown', press, true)
    const focus = () => {
      // Its shortcut brings it up under the pointer. A press meant for the app below must allow nothing.
      windowCameUp()
      document.querySelector('textarea')?.focus()
    }
    window.addEventListener('focus', focus)
    // A link inside the chat leads to the app's window.
    const stop = useNavigation.subscribe(({ route }) => openInApp(pathOf(route)))
    return () => {
      window.removeEventListener('keydown', press, true)
      window.removeEventListener('focus', focus)
      stop()
    }
  }, [])

  return (
    <div className="flex h-full flex-col bg-background text-base text-foreground ring-1 ring-ring-menu ring-inset">
      <header className="drag flex h-11 shrink-0 items-center gap-0.5 pr-2 pl-4">
        <LogoMarkSmall className="mr-2 size-[18px] text-icon" />
        <h1 className="min-w-0 flex-1 truncate text-sm font-medium">Ask Nexus</h1>
        {auth.status === 'signed-in' && <OrgPill org={auth.account.org} />}
        <Menu>
          <MenuTrigger asChild>
            <IconButton icon={MoreHorizontal} label="More" />
          </MenuTrigger>
          <MenuContent align="end">
            <MenuItem icon={SquarePen} keys={keyCaps('Mod+N')} onSelect={() => setChat(null)}>
              New session
            </MenuItem>
            <MenuItem icon={Settings} keys={keyCaps('Mod+,')} onSelect={() => openInApp('/settings')}>
              Settings
            </MenuItem>
          </MenuContent>
        </Menu>
        <IconButton icon={Maximize2} label="Open in the app window" shortcut={keyCaps('Mod+Enter')} onClick={() => openInApp(chat ? pathTo(chat) : '/')} />
        <IconButton icon={X} label="Close" shortcut={keyCaps('Escape')} onClick={close} />
      </header>
      {auth.status === 'signed-out' ? (
        <EmptyState className="flex-1" title="Sign in to ask Nexus" description="Ask Nexus requires an account. Sign in from the app window and it works here too." action={<Button variant="primary" onClick={() => openInApp('/')}>Open Nexus</Button>} />
      ) : auth.status === 'checking' ? (
        <div className="animate-wait flex flex-1 items-center justify-center">
          <Spinner size={16} />
        </div>
      ) : (
        <div key={epoch} className="flex min-h-0 flex-1 flex-col">
          <MoveHere chat={chat} onMove={setChat} />
          {chat ? <Chat key={chat} chat={chat} /> : <Fresh name={auth.account.userName} onStart={setChat} />}
        </div>
      )}
    </div>
  )
}

/** The organization this window acts in. Picking another moves the whole app there. */
function OrgPill({ org }: { org?: string | null }) {
  const { data: orgs = [], switching } = useOrgs()
  useStayPinned()
  const here = orgs.find(({ id }) => id === org)
  if (!here) return null
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" aria-label={`Organization: ${orgName(here)}`} className="min-w-0 max-w-40 gap-1" disabled={!switching || orgs.length < 2}>
          <span className="truncate">{orgName(here)}</span>
          <Icon icon={ChevronDown} size={12} className="text-faint" />
        </Button>
      </MenuTrigger>
      <MenuContent align="end">
        {orgs.map((one) => (
          <MenuCheckItem key={one.id} checked={one.id === org} onSelect={() => one.id !== org && pickOrg(one.id)}>
            <span className="flex flex-col py-0.5">
              <span className="truncate">{orgName(one)}</span>
              <span className="truncate text-xs text-faint">{orgMeta(one)}</span>
            </span>
          </MenuCheckItem>
        ))}
      </MenuContent>
    </Menu>
  )
}

/** The session the app's window shows, unless it is here already or an answer is coming in here. */
function MoveHere({ chat, onMove }: { chat: string | null; onMove(chat: string): void }) {
  const shown = useShown()
  const there = useSessionRow(shown)
  const here = useSessionRow(chat ?? undefined)
  if (!shown || !there || shown === chat || here?.busy) return null
  return (
    <div className="mx-3 mb-1.5 flex h-8.5 shrink-0 items-center gap-2 rounded-control bg-hover px-2.5 text-sm">
      <Icon icon={MessageSquareShare} size={15} className="text-muted-foreground" />
      <span className="min-w-0 flex-1 truncate">{there.title}</span>
      <Button size="sm" onClick={() => onMove(shown)}>
        Move here
      </Button>
    </div>
  )
}

function Chat({ chat }: { chat: string }) {
  // Its row comes with the list, a moment after Gateway made it.
  if (useSessionRow(chat)) return <SessionView session={chat} compact />
  return (
    <div className="animate-wait flex flex-1 items-center justify-center" aria-label="Opening the session">
      <Spinner size={16} />
    </div>
  )
}

function Fresh({ name, onStart }: { name: string | null; onStart(chat: string): void }) {
  const { send, starting, model, pick } = useStartWithoutProject(DRAFT, onStart)
  const first = name?.trim().split(/\s+/)[0]

  return (
    <>
      <div className="scroll-y flex min-h-0 flex-1 flex-col items-center justify-center gap-5 px-6 py-4 text-center">
        <p className="text-lg text-foreground">
          {first ? `Hi ${first},` : 'Hi,'}
          <br />
          what&apos;s on your mind?
        </p>
        <div className="flex flex-col items-center gap-1.5">
          {IDEAS.map((idea) => (
            <Button key={idea} size="sm" onClick={() => writeDraft(DRAFT, idea)}>
              {idea}
            </Button>
          ))}
        </div>
      </div>
      <div className="shrink-0 px-3 pb-3">
        <Composer draft={DRAFT} blocked={starting} placeholder="Ask anything" onSend={send}>
          <ModelChip value={model} onPick={pick} />
        </Composer>
      </div>
    </>
  )
}
