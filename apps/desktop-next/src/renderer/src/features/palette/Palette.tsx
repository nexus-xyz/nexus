import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useVirtualizer } from '@tanstack/react-virtual'
import { Box, Building2, FileText, Inbox, MessageSquare, Play, Settings, SquarePen, UserRound, UsersRound } from 'lucide-react'
import type { SearchHit } from '@shared/rest/search'
import { layout, searchSettings } from '@/features/settings'
import { cn } from '@/lib/cn'
import { useAccess } from '@/models/access'
import { keyCaps } from '@/models/keys'
import { useSignedIn } from '@/models/account'
import { navigate, useNavigation } from '@/models/navigation'
import { orgMeta, orgName, pickOrg, useOrgs } from '@/models/orgs'
import { commands, menuEntries, type MenuEntry, railTabs, settingsSections, tools } from '@/models/registry'
import { sessionOf, useLists, listsOf, useSidebar, useWantedMessage } from '@/models/sessions'
import { useLocalReady } from '@/models/connection'
import { call, platform } from '@/services/platform'
import { failed } from '@/models/notices'
import { runSaved, useProjectCommands } from '@/models/workbench/commands'
import type { ProjectCommand } from '@shared/nexus-kit/protocol/types'
import { Highlight, Icon, Keys, Modal, ProjectIcon, SearchRow, Spinner, StatusMark } from '@/ui'
import { hiddenGroup } from './hidden'
import { arrange, type Group, type Item, joined, nextGroup, scoped } from './rows'

type Line = { head: string } | { item: Item; at: number }
const RECENT = 8
const NONE: readonly ProjectCommand[] = []
/** The session menu's rows that a command already is. */
const TWICE = ['session.menu.copy-markdown', 'session.menu.export']
const HIT_ICONS: Record<string, typeof Box> = { session: MessageSquare, artifact: FileText, member: UsersRound, invitation: UsersRound, team: UsersRound, model: Box, policy: Box }

/** Where a hit of Gateway's search leads. */
function open(hit: SearchHit, words: string) {
  if (hit.entity === 'session') {
    if (hit.snippet) useWantedMessage.setState({ session: hit.id, at: hit.snippet, words })
    navigate('session', { session: hit.id })
  }
  else if (hit.entity === 'artifact') navigate('library', { open: hit.id })
  else navigate('settings', { section: hit.entity === 'team' ? 'teams' : hit.entity === 'model' || hit.entity === 'policy' ? 'models' : 'members' })
}

/** Finds a session, a page or a command, from the keyboard. */
export function Palette({ close, query: start = '' }: { close(): void; query?: string }) {
  const [query, setQuery] = useState(start)
  const orgs = useOrgs().data
  const here = useSignedIn()?.org
  const signedIn = here !== undefined
  const access = useAccess()
  // A late search result can insert rows before the one the person picked.
  const [picked, setPicked] = useState<string>()
  const all = commands.use()
  const entries = menuEntries.use()
  const sections = settingsSections.use()
  // What a layout hides, the palette lists under its own head.
  const shownTools = tools.use()
  const shownTabs = railTabs.use()
  const sessions = useLists((s) => s.sessions)
  const { visible: projects, aliases } = useLists((s) => s.joined)
  const route = useNavigation((s) => s.route)
  const current = sessionOf(route) || undefined

  const row = current ? sessions.get(current)?.row : undefined
  const runs = useProjectCommands(current ?? '', !row?.project || row.archived).data ?? NONE

  const { scope, words } = scoped(query)
  // Gateway is asked once the typing pauses.
  const typed = scope === 'all' && signedIn ? words : ''
  const [asked, setAsked] = useState('')
  useEffect(() => {
    const timer = setTimeout(setAsked, 120, typed)
    return () => clearTimeout(timer)
  }, [typed])
  const search = useQuery({ queryKey: ['search', here, asked], queryFn: () => call('search.find', { query: asked }), enabled: asked !== '', staleTime: 30_000, retry: false })
  // The words in this computer's sessions, which the engine searches. Gateway's answer has those of the cloud's own.
  const engine = useLocalReady() && platform().has.localEngine
  const [typedHere, setTypedHere] = useState('')
  const here3 = scope === 'all' && engine && words.length >= 3 ? words : ''
  useEffect(() => {
    const timer = setTimeout(setTypedHere, 120, here3)
    return () => clearTimeout(timer)
  }, [here3])
  const said = useQuery({ queryKey: ['search-messages', typedHere], queryFn: () => call('local.search', { query: typedHere }), enabled: typedHere !== '', staleTime: 10_000, retry: false })
  const searching = scope === 'all' && words !== '' && ((signedIn && (words !== asked || search.isFetching)) || (here3 !== '' && (here3 !== typedHere || said.isFetching)))
  // Only names of these are searched.
  const namesOnly = [...sessions.values()].some(({ server, row }) => server === 'cloud' && row.project)

  const local = useMemo((): Group[] => {
    const to = (query: string) => () => (setQuery(query), setPicked(undefined))
    const accounts: Group = {
      head: 'Your accounts',
      typed: scope === 'all',
      items: (orgs ?? []).map((org) => ({ id: org.id, label: orgName(org), words: org.slug ?? '', hint: org.id === here ? `${orgMeta(org)} · current` : orgMeta(org), icon: org.personal ? UserRound : Building2, run: () => void (org.id !== here && pickOrg(org.id)) })),
    }
    if (scope === 'orgs') return [{ ...accounts, typed: false }]
    const page = (id: string, label: string, icon: typeof Box, run: () => void, more?: string): Item => ({ id: `go.${id}`, label, icon, words: more, run })
    const pages: Group = {
      head: 'Go to',
      items: [
        { ...page('new', 'New session', SquarePen, () => commands.get('session.new')?.run(), 'ask start conversation'), keys: commands.get('session.new')?.keys },
        ...(signedIn ? [page('library', 'Artifacts', FileText, () => navigate('library', {}), 'library shared pages links'), page('inbox', 'Inbox', Inbox, () => navigate('inbox', {}), 'notifications needs you needs input approvals')] : []),
        page('settings', 'Settings', Settings, () => navigate('settings'), 'preferences theme appearance'),
        ...(orgs && orgs.length > 1 ? [{ ...page('orgs', 'Switch organization', Building2, to('@'), 'company workspace account'), stays: true }] : []),
      ],
    }
    // Found as the search in Settings finds them, best first.
    const settings: Group = {
      head: 'Settings',
      typed: scope !== 'pages',
      ranked: words !== '',
      items: words
        ? searchSettings(layout(sections, access), access, words, scope === 'all')
            // Commands are in this list themselves, so their shortcuts are not.
            .filter(({ to }) => 'section' in to && (to.section !== 'shortcuts' || !to.row || to.row === 'shortcut'))
            .map(({ key, label, where, to }) => ({ id: `settings.${key}`, label, hint: where, icon: sections.find(({ id }) => 'section' in to && id === to.section)?.icon ?? Settings, run: () => 'section' in to && navigate('settings', to.row ? { section: to.section, row: to.row } : { section: to.section }) }))
        : sections.filter((section) => (signedIn || !section.account) && (section.visible?.(access) ?? true)).map((section) => ({ id: `settings.${section.id}`, label: section.label, icon: section.icon ?? Settings, run: () => navigate('settings', { section: section.id }) })),
    }
    if (scope === 'pages') return [pages, settings]
    const about = { session: current ?? '' }
    const mine: Group = {
      head: 'This session',
      items: !current
        ? []
        : (entries as unknown as MenuEntry<'session'>[])
            .filter((entry) => entry.menu === 'session' && !TWICE.includes(entry.id) && entry.when?.(about) !== false)
            .sort((a, b) => (a.group ?? 0) - (b.group ?? 0) || (a.order ?? 0) - (b.order ?? 0))
            .map((entry) => ({ id: entry.id, label: typeof entry.label === 'function' ? entry.label(about) : entry.label, icon: entry.icon, keys: entry.keys, run: () => entry.run(about) })),
    }
    // The commands saved for the session's project, which run in a terminal beside it.
    const saved: Group = { head: 'Saved commands', items: !current ? [] : runs.map((one) => ({ id: `run.${one.id}`, label: `Run ${one.name}`, hint: one.command, icon: Play, run: () => void runSaved(current, one).catch(failed("The command didn't start")) })) }
    const doable = new Map<string, Item[]>()
    for (const command of all) {
      if (command.palette === false || command.when?.() === false) continue
      const label = command.now ? command.now() : command.label
      if (!label) continue
      const head = command.group ?? 'Commands'
      const list = doable.get(head) ?? doable.set(head, []).get(head)!
      list.push({ id: command.id, label, words: command.words, icon: command.icon, keys: command.keys, run: command.run })
    }
    const actions = [...doable].map(([head, items]): Group => ({ head, items }))
    const hidden = hiddenGroup(current, signedIn, { commands: all, menus: entries, tools: shownTools, rail: shownTabs })
    if (scope === 'actions') return [mine, saved, ...actions, hidden]
    const names = new Map(projects.map(({ id, name }) => [id, name]))
    for (const [folder, project] of aliases) names.set(folder, names.get(project)!)
    // Put away ones show only when the person looks for them.
    const recent: Group = {
      head: 'Sessions',
      first: RECENT,
      items: [...sessions.values()]
        .filter(({ row }) => words || !row.archived)
        .sort((a, b) => Date.parse(b.row.actedAt ?? b.row.updatedAt) - Date.parse(a.row.actedAt ?? a.row.updatedAt))
        .map(({ row }) => ({ id: row.id, label: row.title || 'New session', hint: row.archived ? 'Archived' : names.get(row.project ?? ''), run: () => navigate('session', { session: row.id }) })),
    }
    const inProject: Group = { head: 'New session in', typed: true, items: projects.map(({ id, name }) => ({ id: `new.${id}`, label: `New session in ${name}`, icon: ProjectIcon, run: () => navigate('home', { project: id }) })) }
    // New session is among the pages already.
    const others = actions.map(({ head, items }) => ({ head, items: items.filter(({ id }) => id !== 'session.new') }))
    return [recent, mine, { ...saved, typed: true }, pages, ...others, hidden, settings, inProject, accounts]
  }, [all, runs, entries, sections, shownTools, shownTabs, access, sessions, projects, aliases, current, scope, words, orgs, here, signedIn])

  const { data: messages } = said
  const groups = useMemo(() => {
    const found: Group[] = []
    for (const hit of search.data && asked === words ? search.data : []) {
      const head = hit.entity === 'session' ? 'Sessions' : hit.group
      const item: Item = { id: hit.id, label: hit.title, hint: hit.snippet ?? hit.subtitle, icon: HIT_ICONS[hit.entity], run: () => open(hit, words) }
      const group = found.find((one) => one.head === head)
      if (group) group.items.push(item)
      else found.push({ head, items: [item] })
    }
    const told = new Set(found.flatMap((group) => group.items.map((item) => item.id)))
    const inMessages = (typedHere === words ? (messages ?? []) : []).flatMap(({ session, seq, snippet }): Item[] => {
      const row = sessions.get(session)?.row
      return row && !told.has(session) ? [{ id: session, label: row.title || 'New session', hint: snippet, run: () => (useWantedMessage.setState({ session, at: seq, words }), navigate('session', { session })) }] : []
    })
    if (inMessages.length) found.push({ head: 'In messages', items: inMessages })
    // Gateway and the engine match more than titles, so their hits are not filtered again.
    return joined(arrange(local, words), found)
  }, [local, search.data, asked, words, messages, typedHere, sessions])

  const lines: Line[] = []
  const choices: Item[] = []
  for (const { head, items } of groups) {
    lines.push({ head })
    for (const item of items) {
      lines.push({ item, at: choices.length })
      choices.push(item)
    }
  }
  const count = choices.length
  const at = picked === undefined ? 0 : Math.max(0, choices.findIndex((item) => item.id === picked))
  const pick = (index: number) => setPicked(choices[index]?.id)

  const run = (item: Item) => {
    if (item.stays) return item.run()
    close()
    // The palette gives the focus back before the command runs.
    setTimeout(item.run)
  }
  const press = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return
    if (e.key === 'ArrowDown') pick((at + 1) % Math.max(count, 1))
    else if (e.key === 'ArrowUp') pick((at - 1 + count) % Math.max(count, 1))
    else if (e.key === 'Tab') pick(nextGroup(groups.map((group) => group.items.length), at, e.shiftKey))
    else if (e.key === 'Enter') {
      const item = choices[at]
      if (item) run(item)
    } else return
    e.preventDefault()
  }

  return (
    <Modal title="Search" onClose={close} className="top-[16vh] phone:top-[calc(var(--seen-top)+max(8px,env(safe-area-inset-top)))] w-[min(640px,calc(100vw-32px))]">
      <SearchRow
        large
        trailing={searching && <Spinner />}
        autoFocus
        role="combobox"
        aria-expanded
        aria-controls="palette-list"
        aria-activedescendant={count ? `palette-${at}` : undefined}
        aria-label="Search or jump to"
        placeholder="Search or jump to…"
        value={query}
        onChange={(e) => {
          // The list of shortcuts is a page of Settings.
          if (e.target.value === '?') return run({ id: 'shortcuts', label: '', run: () => navigate('settings', { section: 'shortcuts' }) })
          setQuery(e.target.value)
          setPicked(undefined)
        }}
        onKeyDown={press}
      />
      {count > 0 ? (
        <Lines lines={lines} at={at} onHover={pick} onRun={run} />
      ) : (
        <p className="py-10 text-center text-sm text-muted-foreground">
          {searching ? 'Searching…' : words ? `Nothing matches “${words}”.` : 'Nothing here yet'}
          {!searching && words && namesOnly && <span className="mt-1 block text-xs text-faint">Cloud sessions in a project can only be searched by name.</span>}
        </p>
      )}
      {search.isError && <p className="px-4 py-1.5 text-xs text-muted-foreground">Search isn&apos;t available right now. Showing what is already loaded.</p>}
      <p className="flex h-9 shrink-0 items-center gap-4 border-t border-border px-3 text-xs whitespace-nowrap text-faint">
        <Hint of="↵">Open</Hint>
        <Hint of="Esc">Close</Hint>
        <span className="flex-1" />
        <Hint of="?">Shortcuts</Hint>
        <Hint of="&gt;">Actions</Hint>
        <Hint of="/">Pages</Hint>
        <Hint of="@">Accounts</Hint>
      </p>
    </Modal>
  )
}

const Hint = ({ of, children }: { of: string; children: string }) => (
  <span className="flex items-center gap-1.5">
    <Keys small caps={[of]} />
    {children}
  </span>
)

function Lines({ lines, at, onHover, onRun }: { lines: Line[]; at: number; onHover(at: number): void; onRun(item: Item): void }) {
  const box = useRef<HTMLDivElement>(null)
  // A session at work, or one that asks, says so here as it does in the sidebar.
  const rail = useSidebar((s) => s.rail)
  const marks = useMemo(() => new Map([...rail.waiting, ...listsOf(rail.work).flatMap(({ rows }) => rows)].map(({ id, mark }) => [id, mark])), [rail])
  // eslint-disable-next-line react-hooks/incompatible-library
  const list = useVirtualizer({ count: lines.length, getScrollElement: () => box.current, estimateSize: (i) => ('head' in lines[i]! ? 30 : 32), overscan: 6, paddingStart: 6, paddingEnd: 6 })
  useEffect(() => list.scrollToIndex(lines.findIndex((line) => 'item' in line && line.at === at)), [list, lines, at])
  return (
    <div ref={box} id="palette-list" role="listbox" aria-label="Results" className="scroll-y max-h-[min(388px,55vh)] phone:max-h-[calc(var(--seen-height)-120px)]">
      <div className="relative isolate" style={{ height: list.getTotalSize() }}>
        <Highlight of='[aria-selected="true"]' className="highlight-quick" />
        {list.getVirtualItems().map(({ index, start, size }) => {
          const line = lines[index]!
          const style = { top: start, height: size }
          if ('head' in line)
            return (
              <div key={line.head} className="absolute inset-x-1.5 flex items-end px-2.5 pb-1.5 text-xs font-medium text-faint" style={style}>
                {line.head}
              </div>
            )
          const { item } = line
          return (
            <div
              key={item.id}
              id={`palette-${line.at}`}
              role="option"
              aria-selected={line.at === at}
              onPointerMove={() => onHover(line.at)}
              onClick={() => onRun(item)}
              className="absolute inset-x-1.5 flex items-center gap-2.5 rounded-control px-2.5 text-sm text-foreground"
              style={style}
            >
              {/* One column for what stands for it, so that all the names line up. */}
              <span className="flex size-4 shrink-0 items-center justify-center text-icon">{item.icon ? <Icon icon={item.icon} /> : <StatusMark mark={marks.get(item.id) ?? 'idle'} />}</span>
              <span className={cn('min-w-0 truncate', item.hint && 'max-w-3/4')}>{item.label}</span>
              {item.hint && <span className="min-w-0 flex-1 truncate text-faint">{item.hint}</span>}
              {item.keys && <Keys quiet caps={keyCaps(item.keys)} className="ml-auto" />}
            </div>
          )
        })}
      </div>
    </div>
  )
}
