import { type KeyboardEvent, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { ChevronDown, ChevronLeft, ChevronRight, Globe, Square } from 'lucide-react'
import { openAddress, useServers } from '@/features/browser'
import { platform } from '@/services/platform'
import { navigate } from '@/models/navigation'
import { openTool } from '@/models/pane'
import { useLive, useSessionRow, useWhole } from '@/models/sessions'
import { askedOf, toolDetail, toolWords } from '@/lib/toolWords'
import { offers } from '@/models/workbench/server'
import { changeTerminal, isCommand, isOpen, useTerminals } from '@/models/workbench/terminals'
import { failed } from '@/models/notices'
import { now } from '@/services/core'
import { useTick } from '@/lib/useTick'
import { agentName, duration, modelName } from '@/lib/format'
import { cn } from '@/lib/cn'
import { AnimatedList, Button, Icon, IconButton, Spinner, Swap } from '@/ui'
import { type AgentNode, doing, flat, linesOf, stepLine, tally } from '../crewTree'
import { goTo } from '../find'
import { type Hue, hueOf, huesOf } from '../hues'
import { forPerson, isPlan, isSecret, isSignIn } from '../prompts'
import { isQuestion } from '../questions'
import { live } from '../subsessions'
import { AgentMark, stateWord } from './AgentStatus'
import { CrewMap } from './CrewMap'
import { Pulse } from './Pulse'
import { Requests } from './Permission'
import { Prompts } from './PromptCard'
import { stopCrew } from './CrewLine'
import { Section } from './Section'

/** Waiting cards pinned on top of the list. */
const WAITING = 2

const span = (node: AgentNode) => (node.from ? duration(Math.max(0, (node.to ? Date.parse(node.to) : now()) - Date.parse(node.from))) : undefined)
const meta = (node: AgentNode) => [node.kind === 'session' && node.agent && agentName(node.agent), node.role, !!node.steps && (node.steps === 1 ? '1 step' : `${node.steps} steps`), node.cost && `$${node.cost.toFixed(2)}`, span(node)].filter(Boolean).join(' · ')

export type CrewView = 'list' | 'map'

/** What the agents do, for the head of their section: what wants a look first, then what works and what is done. */
export function crewSummary(root: AgentNode, at = now()) {
  const { look, working, done } = tally(root, at)
  const words = [look > 0 && `${look} need${look === 1 ? 's' : ''} you`, working > 0 && `${working} working`, done > 0 && `${done} done`].filter(Boolean).join(' · ')
  // The words count up and down in place.
  return words ? <Swap of={words}>{words}</Swap> : undefined
}

/** The model it runs on, or for a subsession without one its agent. */
const modelOf = (node: AgentNode) => (node.model ? modelName(node.model) : node.kind === 'session' && node.agent ? agentName(node.agent) : undefined)

/** The agents as a list, a map or one agent's detail. The pane's switch picks the list or the map. */
export function Crew({ session, root, view, onView }: { session: string; root: AgentNode; view: CrewView; onView(view: CrewView): void }) {
  const [detail, setDetail] = useState<string>()
  const [picked, setPicked] = useState(root.id)
  useTick(1000)
  const all = flat(root)
  const hues = huesOf(root)
  const shown = all.find((node) => node.id === detail)
  const panel = useRef<HTMLDivElement>(null)
  const restore = useRef(false)
  useLayoutEffect(() => {
    if (!restore.current) return
    restore.current = false
    panel.current?.querySelector<HTMLElement>('[data-node][tabindex="0"]')?.focus()
  }, [view, detail])
  const switchTo = (next: CrewView, keyboard: boolean) => {
    restore.current = keyboard
    setDetail(undefined)
    onView(next)
  }
  if (shown)
    return <Detail node={shown} root={session} back={(keyboard) => switchTo(view, keyboard)} />
  if (view === 'map')
    return (
      <div
        ref={panel}
        className="flex min-h-64 flex-1 flex-col gap-1.5"
        onKeyDown={(e) => {
          if (e.key !== 'Escape' || e.defaultPrevented || e.nativeEvent.isComposing || e.target instanceof HTMLInputElement) return
          e.preventDefault()
          e.stopPropagation()
          switchTo('list', true)
        }}
      >
        <CrewMap root={root} hues={hues} selected={picked} onSelect={setPicked} onOpen={(id) => (setPicked(id), setDetail(id))} />
      </div>
    )
  return (
    <div ref={panel} className="flex flex-col gap-2">
      <Waiting root={root} />
      <Tree root={root} hues={hues} picked={picked} pick={setPicked} open={setDetail} />
      {root.children.length === 0 && <p className="px-3 text-xs text-faint">Sub-agents and subsessions show here when the main agent starts them.</p>}
    </div>
  )
}

function Tree({ root, hues, picked, pick, open }: { root: AgentNode; hues: ReadonlyMap<string, Hue>; picked: string; pick(id: string): void; open(id: string): void }) {
  const [folded, setFolded] = useState<ReadonlySet<string>>(new Set())
  const [peek, setPeek] = useState<string>()
  const list = useRef<HTMLDivElement>(null)
  const lines = linesOf(root, folded)
  const at = Math.max(0, lines.findIndex(({ node }) => node.id === picked))
  const go = (to: number) => {
    const node = lines[Math.min(lines.length - 1, Math.max(0, to))]!.node
    pick(node.id)
    list.current?.querySelector<HTMLElement>(`[data-node="${CSS.escape(node.id)}"]`)?.focus()
  }
  const fold = (id: string, closed: boolean) => setFolded(new Set(closed ? [...folded, id] : [...folded].filter((one) => one !== id)))
  const press = (event: KeyboardEvent) => {
    const { node, parent } = lines[at]!
    const parts = node.children.length > 0
    if (event.key === 'ArrowDown') go(at + 1)
    else if (event.key === 'ArrowUp') go(at - 1)
    else if (event.key === 'Home') go(0)
    else if (event.key === 'End') go(lines.length - 1)
    else if (event.key === 'ArrowRight' && parts) folded.has(node.id) ? fold(node.id, false) : go(at + 1)
    else if (event.key === 'ArrowLeft') parts && !folded.has(node.id) ? fold(node.id, true) : go(lines.findIndex((one) => one.node.id === parent))
    else if (event.key === ' ') setPeek(peek === node.id ? undefined : node.id)
    else if (event.key === 'Enter') open(node.id)
    else return
    event.preventDefault()
  }
  const time = now()
  return (
    <div ref={list}>
    {/* A helper that starts drops in under the agent that started it; one that goes leaves softly. */}
    <AnimatedList as="ul" role="tree" aria-label="Agents" onKeyDown={press} className="flex flex-col">
      {lines.map(({ node, depth }, i) => {
        const say = doing(node, time)
        const model = modelOf(node)
        return (
        <li key={node.id} role="none">
          <div className="flex items-stretch" style={{ paddingLeft: Math.max(0, depth - 1) * 14 }}>
            {depth > 0 && <span aria-hidden className="ml-2 w-2.5 shrink-0 border-l border-border" />}
            <button
              type="button"
              role="treeitem"
              aria-level={depth + 1}
              aria-selected={i === at}
              aria-expanded={node.children.length ? !folded.has(node.id) : undefined}
              data-node={node.id}
              tabIndex={i === at ? 0 : -1}
              onFocus={() => pick(node.id)}
              onClick={() => open(node.id)}
              title={meta(node)}
              className="focus-ring transition-state flex min-w-0 flex-1 items-center gap-2.5 rounded-md px-2 py-1.5 text-left hover:bg-hover"
            >
              <AgentMark node={node} />
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="flex min-w-0 items-center gap-1.5">
                  <span className="truncate text-sm text-foreground">{node.name}</span>
                  {model && <span className="shrink-0 rounded-sm px-1 text-xs text-muted-foreground ring-1 ring-border ring-inset">{model}</span>}
                </span>
                {/* What it does now, in a few words. One state takes the other's place in the same row. */}
                <Swap of={say.words} line soft className={cn('text-xs', say.look ? 'text-foreground' : 'text-faint')}>
                  <span className="truncate">{say.words}</span>
                </Swap>
              </span>
              {/* How busy it was lately, in its colour as on the map. Once it rests: how long it took. */}
              {node.state === 'running' && node.beats.length > 0 ? <Pulse beats={node.beats} at={time} hue={hueOf(hues, node.id)} /> : <span className="shrink-0 text-xs text-faint tabular-nums">{span(node)}</span>}
            </button>
            {node.children.length > 0 && <IconButton size="sm" tabIndex={-1} icon={folded.has(node.id) ? ChevronRight : ChevronDown} label={folded.has(node.id) ? `Show what ${node.name} started` : `Hide what ${node.name} started`} onClick={() => fold(node.id, !folded.has(node.id))} />}
          </div>
          {peek === node.id && (
            <div className="flex" style={{ paddingLeft: Math.max(0, depth - 1) * 14 }}>
              {depth > 0 && <span aria-hidden className="ml-2 w-2.5 shrink-0 border-l border-border" />}
              <Peek node={node} />
            </div>
          )}
        </li>
        )
      })}
    </AnimatedList>
    </div>
  )
}

/** Subsessions that wait on the person, the longest first, answered here by the same guarded rows as their cards. */
function Waiting({ root }: { root: AgentNode }) {
  const waiting = flat(root)
    .filter((node) => node.kind === 'session' && node.state === 'needs')
    .sort((a, b) => (a.from ?? '').localeCompare(b.from ?? ''))
  if (waiting.length === 0) return null
  return (
    <div className="flex flex-col gap-2">
      {waiting.slice(0, WAITING).map((node) => (
        <Need key={node.id} node={node} />
      ))}
      {waiting.length > WAITING && <p className="px-2 text-xs text-faint">{waiting.length - WAITING} more waiting</p>}
    </div>
  )
}

function Need({ node }: { node: AgentNode }) {
  const row = useSessionRow(node.session)
  const all = useLive(node.session, (s) => s.prompts)
  const tools = useMemo(() => all.filter((one) => forPerson(one) && !isQuestion(one) && !isPlan(one) && !isSecret(one) && !isSignIn(one)), [all])
  const signs = all.some(isSignIn)
  const waited = row?.attentionAt ? duration(Math.max(0, now() - Date.parse(row.attentionAt))) : undefined
  return (
    <section aria-label={`${node.name} needs input`} className="flex flex-col gap-1.5">
      <p className="truncate px-1 text-xs text-waiting">{['Needs input', waited, node.name].filter(Boolean).join(' · ')}</p>
      {signs ? (
        <Prompts session={node.session} />
      ) : tools.length ? (
        <div data-prompts>
          <Requests session={node.session} prompts={tools} agent={row?.agent} quiet />
        </div>
      ) : (
        <Button size="sm" className="self-start" onClick={() => navigate('session', { session: node.session })}>
          Answer in conversation
        </Button>
      )}
    </section>
  )
}

function useSteps(node: AgentNode) {
  const rows = useLive(node.session, (s) => s.rows)
  const state = useWhole(node.session, node.kind === 'session')
  if (node.kind !== 'session') return { own: node.latest, empty: 'Nothing yet.', count: node.steps }
  const own = rows.filter((row) => row.kind === 'tool').map((row) => {
    if (row.state !== 'waiting' && row.state !== 'denied' && row.state !== 'running') return stepLine(row)
    const words = toolWords(row.name, row.input)
    return `${row.state === 'running' ? words.now : words.verb} ${toolDetail(askedOf(row.name, row.input))}`.trim()
  })
  const empty = state === 'reading' ? 'Loading…' : state === 'failed' ? "Couldn't load the steps." : 'Nothing yet.'
  return { own, empty, count: state === 'whole' ? own.length : undefined }
}

function Peek({ node }: { node: AgentNode }) {
  const { own, empty } = useSteps(node)
  return (
    <ul className="animate-fade min-w-0 flex-1 pb-1.5 pl-6.5 text-xs text-muted-foreground">
      {own.length === 0 ? <li>{empty}</li> : own.slice(-3).map((step, n) => <li key={n} className="truncate font-mono">{step}</li>)}
    </ul>
  )
}

function Detail({ node, root, back }: { node: AgentNode; root: string; back(keyboard: boolean): void }) {
  const { own, empty, count } = useSteps(node)
  const facts: [string, string | number | undefined][] = [
    ['Status', stateWord(node)],
    ['Steps', count],
    ['Elapsed', span(node)],
    ['Model', node.model && modelName(node.model)],
    ['Cost', node.cost && `$${node.cost.toFixed(2)}`],
  ]
  const openIt = () => (node.kind === 'session' ? navigate('session', { session: node.session }) : goTo(root, node.row ?? ''))
  return (
    <section
      aria-label={node.name}
      className="flex flex-col gap-2 px-1"
      onKeyDown={(e) => {
        if (e.key !== 'Escape' || e.defaultPrevented || e.nativeEvent.isComposing) return
        e.preventDefault()
        e.stopPropagation()
        back(true)
      }}
    >
      <Button size="sm" variant="ghost" icon={ChevronLeft} autoFocus className="self-start" onClick={(e) => back(e.detail === 0)}>
        Back to Agents
      </Button>
      <h3 className="selectable px-2 font-medium text-foreground">{node.name}</h3>
      <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 px-2 text-sm">
        {facts.map(
          ([name, value]) =>
            value !== undefined && (
              <div key={name} className="contents">
                <dt className="text-muted-foreground">{name}</dt>
                <dd className="text-foreground">{value}</dd>
              </div>
            ),
        )}
      </dl>
      <h4 className="px-2 text-xs text-muted-foreground">Latest</h4>
      {own.length === 0 ? (
        <p className="px-2 text-sm text-faint">{empty}</p>
      ) : (
        <ul className="flex flex-col gap-0.5 px-2 font-mono text-xs text-muted-foreground">
          {own.slice(-8).map((step, n) => (
            <li key={n} className="truncate">
              {step}
            </li>
          ))}
        </ul>
      )}
      <div className="flex flex-wrap gap-1 px-1">
        {node.kind !== 'lead' && (
          <Button size="sm" onClick={openIt}>
            {node.state === 'needs' ? 'Answer in conversation' : node.kind === 'session' ? 'Open the conversation' : 'Open its timeline'}
          </Button>
        )}
        {node.kind === 'lead' && (
          <Button size="sm" onClick={() => goTo(root, '')}>
            Open the conversation
          </Button>
        )}
        {node.kind === 'session' && live(node.state) && (
          <Button size="sm" variant="ghost" icon={Square} onClick={() => stopCrew([node.session])}>
            Stop
          </Button>
        )}
      </div>
    </section>
  )
}

const SHOWN = 4

/** The commands of the agent that still run. */
export function CrewCommands({ session }: { session: string }) {
  const terminals = useTerminals(session, { enabled: offers(session, 'terminals') })
  const [all, setAll] = useState(false)
  useTick(1000)
  const running = (terminals.data ?? []).filter((one) => isCommand(one) && isOpen(one))
  // The servers this session named that answer now, on this computer: each opens in the Browser.
  const here = useSessionRow(session)?.where.kind === 'local' && platform().has.desktop
  const servers = useServers(session, here)
  if (running.length === 0 && servers.length === 0) return terminals.isLoading ? <Spinner size={14} className="mx-auto text-faint" /> : null
  const stoppable = running.filter((one) => !one.record && !one.stopping)
  const longest = Math.max(0, ...running.map((one) => now() - Date.parse(one.createdAt)))
  const stopAll = () => void Promise.all(stoppable.map((one) => changeTerminal(session, one.id, { kind: 'stop' }))).catch(failed("Couldn't stop the commands"))
  return (
    <>
    {servers.length > 0 && (
      <Section session={session} id="servers" name="Servers" count={servers.length}>
        {servers.map(({ url, title }) => (
          <button key={url} type="button" onClick={() => (openTool(session, 'browser'), void openAddress(session, url, true))} title="Open in Browser" className="focus-ring flex min-w-0 items-center gap-2 rounded-md px-3 py-1.5 text-left hover:bg-hover">
            <Icon icon={Globe} size={14} className="text-faint" />
            <span className="shrink-0 font-mono text-xs text-foreground">{url.replace(/^https?:\/\//, '')}</span>
            <span className="min-w-0 truncate text-xs text-muted-foreground">{title}</span>
          </button>
        ))}
      </Section>
    )}
    {running.length > 0 && (
    <Section
      session={session}
      id="commands"
      name="Commands"
      count={running.length}
      summary={`${running.length} running · longest ${duration(longest)}`}
      action={stoppable.length > 1 && (
        <Button size="sm" variant="ghost" className="font-normal text-muted-foreground hover:text-foreground" onClick={stopAll}>
          Stop all
        </Button>
      )}
    >
      {(all ? running : running.slice(0, SHOWN)).map((one) => (
        <div key={one.id} className="flex items-center gap-2 rounded-md pr-1 hover:bg-hover">
          <button type="button" onClick={() => openTool(session, 'commands')} className="focus-ring flex min-w-0 flex-1 items-center gap-2 rounded-md px-3 py-1.5 text-left">
            <span className="min-w-0 flex-1 truncate font-mono text-xs text-foreground">{one.command ?? one.title}</span>
            {one.state === 'awaitingUser' ? <span className="shrink-0 text-xs text-waiting">Needs input</span> : <span className="shrink-0 text-xs text-faint tabular-nums">{duration(Math.max(0, now() - Date.parse(one.createdAt)))}</span>}
          </button>
          {!one.record && <IconButton size="sm" icon={Square} label="Stop" disabled={!!one.stopping} onClick={() => void changeTerminal(session, one.id, { kind: 'stop' }).catch(failed("Couldn't stop the command"))} />}
        </div>
      ))}
      {running.length > SHOWN && (
        <Button size="sm" variant="ghost" className="self-start" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? 'Fewer commands' : `${running.length - SHOWN} more commands`}
        </Button>
      )}
    </Section>
    )}
    </>
  )
}
