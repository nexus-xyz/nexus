import { type ReactNode, useEffect, useState } from 'react'
import { matches } from '@shared/view-models'
import { X } from 'lucide-react'
import { Lead, Section } from '@/features/settings'
import { bind, defaultKeys, FIXED, resetBindings, useBindings } from '@/models/bindings'
import { useDesktop } from '@/models/desktop'
import { keyCaps, keysLabel, keysOf, modifierNames } from '@/models/keys'
import { type Command, commands } from '@/models/registry'
import { isPhone } from '@/models/settings'
import { refusal } from './refusals'
import { Shortcut } from './Shortcut'
import { type Area, AREAS, areaOf, listedShortcut } from './shown'
import { isGlobal, takenBy } from './taken'
import { Button, EmptyState, IconButton, Keys, SearchField, Tabs, TabsList, TabsTrigger, Tooltip } from '@/ui'

/** Keys of a text box and of menus. They are no commands, so they are only listed. */
const IN_TEXT = [
  ['Send', 'Enter'],
  ['New line', 'Shift+Enter'],
  ['Send after this turn', 'Mod+Enter'],
  ['Close a menu, or stop the answer', 'Escape'],
] as const
const TEXT_AREA: Area = 'Message box'

/** One key and what it does. */
function Line({ anchor, label, hint, children }: { anchor?: string; label: ReactNode; hint?: ReactNode; children: ReactNode }) {
  return (
    <div data-anchor={anchor} className="group/setting flex min-h-11 items-center gap-3 py-1.5">
      <div className="min-w-0 flex-1">
        <div className="text-sm break-words text-foreground">{label}</div>
        {hint && <div className="mt-0.5 text-hint text-pretty text-muted-foreground">{hint}</div>}
      </div>
      {children}
    </div>
  )
}

/** Why the keys are not free for this command. */
function inUse(keys: string, id: string): string | undefined {
  if (isGlobal(keys, useDesktop.getState().state?.prefs.shortcut)) return 'Ask Nexus already uses this shortcut in every app.'
  const taken = takenBy(keys, id)
  return taken && `“${taken}” already uses this shortcut.`
}

export function Shortcuts() {
  const changed = useBindings()
  const desktop = useDesktop((s) => s.state)
  // Settings lists every shortcut, also those of what a layout hides.
  const all = commands.useEvery()
  const [query, setQuery] = useState('')
  const [only, setOnly] = useState(false)
  const [recording, setRecording] = useState<string | null>(null)
  const [problem, setProblem] = useState<{ id: string; text: string } | null>(null)

  // While a key is recorded, the next press is it. It never reaches the app's own shortcuts.
  useEffect(() => {
    if (!recording) return
    const press = (event: KeyboardEvent) => {
      event.preventDefault()
      event.stopPropagation()
      if (['Shift', 'Control', 'Alt', 'Meta'].includes(event.key)) return
      if (event.key === 'Escape') {
        setProblem(null)
        return setRecording(null)
      }
      const keys = keysOf(event)
      if (!/^(Mod|Ctrl|Alt)\+/.test(keys) && !/^(Shift\+)?F\d+$/.test(keys)) return setProblem({ id: recording, text: `Add ${modifierNames()}, so the shortcut doesn't run while you type.` })
      const kept = refusal(keys)
      if (kept) return setProblem({ id: recording, text: kept })
      const taken = inUse(keys, recording)
      if (taken) return setProblem({ id: recording, text: taken })
      bind(recording, keys)
      setProblem(null)
      setRecording(null)
    }
    window.addEventListener('keydown', press, true)
    return () => window.removeEventListener('keydown', press, true)
  }, [recording])

  // Commands without keys that the palette hides are not worth a row.
  const listed = all.filter(listedShortcut).filter((c) => defaultKeys(c) || c.palette !== false)
  const count = Object.keys(changed).length
  const found = listed.filter((c) => (!only || c.id in changed) && matches(query, [c.label, areaOf(c)]))
  const global = desktop && !only && matches(query, ['Global shortcut', 'Ask Nexus'])
  const written = only ? [] : IN_TEXT.filter(([label]) => matches(query, [label, TEXT_AREA]))
  const cards = [
    ...AREAS.map((area) => ({ title: area as string, rows: found.filter((c) => c.keys && areaOf(c) === area), written: area === TEXT_AREA ? written : [] })),
    { title: 'No shortcut', rows: found.filter((c) => !c.keys), written: [] },
  ].filter(({ rows, written }) => rows.length + written.length > 0)

  const row = (command: Command) => {
    const fixed = FIXED.has(command.id)
    const listening = recording === command.id
    const mine = command.id in changed
    return (
      <Line
        key={command.id}
        anchor={command.id}
        label={command.label}
        hint={problem?.id === command.id ? <span role="alert" className="text-destructive">{problem.text}</span> : listening ? 'Press the new shortcut, or Esc to cancel.' : undefined}
      >
        <span className="flex shrink-0 items-center opacity-0 finger:opacity-100 group-focus-within/setting:opacity-100 group-hover/setting:opacity-100">
          {mine && !listening && (
            <Button
              size="sm"
              variant="ghost"
              className="text-muted-foreground"
              onClick={() => {
                // The keys it came with may be another command's by now.
                const usual = defaultKeys(command)
                const taken = usual && inUse(usual, command.id)
                if (taken) return setProblem({ id: command.id, text: taken })
                setProblem(null)
                bind(command.id, undefined)
              }}
            >
              Reset
            </Button>
          )}
          {command.keys && !fixed && !listening && <IconButton size="sm" icon={X} label="Clear" onClick={() => bind(command.id, '')} />}
        </span>
        {mine && <span role="img" aria-label="changed" className="size-1.5 shrink-0 rounded-full bg-waiting" />}
        {fixed ? (
          // No caps: these are not for changing.
          <Tooltip label="Can't be changed">
            <span>
              <Keys quiet caps={keyCaps(command.keys!)} className="gap-1.5 px-1 phone:inline-flex" />
            </span>
          </Tooltip>
        ) : (
          <button
            type="button"
            className="press flex min-h-7 shrink-0 items-center rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-0"
            aria-label={`Change the shortcut of ${command.label}, ${listening ? 'press keys' : command.keys ? keysLabel(command.keys) : 'none'}`}
            onClick={() => {
              setProblem(null)
              setRecording(command.id)
            }}
            onBlur={() => {
              if (!listening) return
              setProblem(null)
              setRecording(null)
            }}
          >
            {listening ? (
              <span className="flex h-6 items-center rounded-sm bg-sunk px-2.5 text-xs text-muted-foreground shadow-field ring-1 ring-ring-field ring-inset">Press keys</span>
            ) : command.keys ? (
              <Keys caps={keyCaps(command.keys)} />
            ) : (
              <span className="flex h-6 items-center rounded-sm px-2 text-xs text-muted-foreground group-hover/setting:bg-control group-hover/setting:text-foreground group-hover/setting:shadow-raised">Add</span>
            )}
          </button>
        )}
      </Line>
    )
  }

  return (
    <>
      <Lead>{isPhone() ? 'Tap' : 'Click'} a shortcut to change it.</Lead>
      <div className="mb-6 flex items-center gap-2">
        <SearchField aria-label="Search shortcuts" placeholder="Search" className="min-w-0 flex-1" value={query} onChange={(e) => setQuery(e.target.value)} />
        <Tabs value={only ? 'changed' : 'all'} onValueChange={(next) => setOnly(next === 'changed')}>
          <TabsList>
            <TabsTrigger value="all">All</TabsTrigger>
            <TabsTrigger value="changed">
              Changed {count > 0 && <span className="text-faint tabular-nums">{count}</span>}
            </TabsTrigger>
          </TabsList>
        </Tabs>
        {count > 0 && <Button onClick={resetBindings}>Reset all</Button>}
      </div>
      {global && (
        <Section title="From any app">
          <Shortcut value={desktop.prefs.shortcut} problem={desktop.shortcutError} />
        </Section>
      )}
      {cards.map(({ title, rows, written }) => (
        <Section key={title} title={title}>
          {rows.map(row)}
          {written.map(([label, keys]) => (
            <Line key={label} label={label}>
              <Keys quiet caps={keyCaps(keys)} className="gap-1.5 px-1 phone:inline-flex" />
            </Line>
          ))}
        </Section>
      ))}
      {!global && cards.length === 0 && <EmptyState title={query ? `No shortcut matches “${query}”` : "You haven't changed a shortcut"} />}
    </>
  )
}
