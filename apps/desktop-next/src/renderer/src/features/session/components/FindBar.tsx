import { useEffect, useMemo, useState } from 'react'
import { ChevronDown, ChevronUp, X } from 'lucide-react'
import { useLive, useWhole } from '@/models/sessions'
import { Icon, IconButton, Input, MenuCheckItem, Tooltip } from '@/ui'
import { matchesIn, type Scope } from '../conversation'
import { openOverlay } from '@/models/overlay'
import { Menu, MenuContent, MenuTrigger } from '@/ui'
import { closeFind, type FindOptions, goTo, mark, patternOf, useTarget } from '../find'

const SCOPES: Record<Scope, string> = { all: 'Everywhere', messages: 'Messages and answers', tools: 'Tools', thinking: 'Thinking' }
const NOUNS = { messages: ['message', 'messages'], tools: ['tool call', 'tool calls'], thinking: ['thought', 'thoughts'] } as const

const OPTIONS = [
  { key: 'cased', label: 'Match case', sign: 'Aa', code: 'KeyC' },
  { key: 'word', label: 'Whole word', sign: 'W', code: 'KeyW' },
  { key: 'regex', label: 'Regular expression', sign: '.*', code: 'KeyR' },
] as const

/** What was looked for last: find opens with it again. */
let last = ''

/** Find in this session: every place it is said, the newest first. */
export function FindBar({ session }: { session: string }) {
  const rows = useLive(session, (s) => s.rows)
  const [query, setQuery] = useState(last)
  // Older messages are read for it. What they have is counted once they are here.
  const whole = useWhole(session, !!query)
  const [options, setOptions] = useState<FindOptions>({})
  const [back, setBack] = useState(0)
  const [scope, setScope] = useState<Scope>('all')
  const pattern = useMemo(() => patternOf(query, options), [query, options])
  const everywhere = useMemo(() => matchesIn(rows, pattern), [rows, pattern])
  const matches = useMemo(() => (scope === 'all' ? everywhere : everywhere.filter((one) => one.kind === scope)), [everywhere, scope])
  const kinds = (['messages', 'tools', 'thinking'] as const).map((kind) => ({ kind, count: everywhere.filter((one) => one.kind === kind).length })).filter(({ count }) => count > 0)
  const counted = ({ kind, count }: (typeof kinds)[number]) => `${count} ${NOUNS[kind][count === 1 ? 0 : 1]}`
  useEffect(() => void (last = query), [query])
  // Counted from the newest, so a new answer does not move the place.
  const here = matches.length ? matches[matches.length - 1 - (back % matches.length)] : undefined
  const key = here && rows[here.row]!.key
  const nth = here?.nth
  useEffect(() => {
    if (key) goTo(session, key, { pattern, nth })
    else mark(null, undefined)
  }, [session, key, nth, pattern])
  useEffect(() => () => void mark(null, undefined), [])
  const step = (by: number) => matches.length && setBack((back + by + matches.length) % matches.length)
  // F3 and Mod+G, pressed anywhere.
  const count = matches.length
  useEffect(
    () =>
      useTarget.subscribe((now, was) => {
        if (now.step && now.step !== was.step && count) setBack((at) => (at + now.step!.by + count) % count)
      }),
    [count],
  )
  const toggle = (option: keyof FindOptions) => (setOptions({ ...options, [option]: !options[option] }), setBack(0))
  return (
    <div
      role="search"
      className="animate-pop absolute inset-x-4 top-head z-20 mt-1 ml-auto flex w-fit flex-col rounded-md bg-lid p-1 shadow-pop ring-1 ring-ring-menu"
      onKeyDown={(e) => {
        if (e.key !== 'Escape' || e.defaultPrevented || e.nativeEvent.isComposing) return
        e.preventDefault()
        e.stopPropagation()
        closeFind()
      }}
    >
      <div className="flex flex-wrap items-center justify-end gap-1">
        <div className="flex flex-1 items-center gap-1">
          <Input
            autoFocus
            aria-label="Find in this session"
            onFocus={(e) => e.currentTarget.select()}
            placeholder="Find in the session"
            value={query}
            onChange={(e) => (setQuery(e.target.value), setBack(0))}
            onKeyDown={(e) => {
              const option = e.altKey && OPTIONS.find(({ code }) => code === e.code)
              if (option) toggle(option.key)
              else if (e.key === 'Enter') step(e.shiftKey ? -1 : 1)
              else return
              e.preventDefault()
              e.stopPropagation()
            }}
            className="h-7 w-52 min-w-24 flex-1 text-sm"
          />
          {OPTIONS.map(({ key, label, sign }) => (
            <Tooltip key={key} label={label}>
              <button type="button" aria-label={label} aria-pressed={!!options[key]} onClick={() => toggle(key)} className="transition-state h-6 min-w-6 rounded-sm px-1 text-xs text-muted-foreground hover:bg-hover aria-pressed:bg-selected aria-pressed:text-foreground">
                {sign}
              </button>
            </Tooltip>
          ))}
        </div>
        <div className="flex items-center gap-1">
          <span role="status" className="w-20 text-center text-xs text-faint">
            {!query ? '' : !pattern ? 'Invalid pattern' : whole === 'reading' ? 'Searching…' : matches.length ? `${(back % matches.length) + 1} of ${matches.length}${whole === 'failed' ? '+' : ''}` : whole === 'failed' ? 'Not found yet' : 'No matches'}
          </span>
          <IconButton icon={ChevronUp} label="Earlier match" size="sm" disabled={!matches.length} onClick={() => step(1)} />
          <IconButton icon={ChevronDown} label="Later match" size="sm" disabled={!matches.length} onClick={() => step(-1)} />
          <IconButton icon={X} label="Close" size="sm" onClick={closeFind} />
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1 px-1 pt-0.5 text-xs text-faint">
        <Menu>
          <MenuTrigger asChild>
            <button type="button" aria-label="Where to find" className="focus-ring transition-state flex h-5 items-center gap-1 rounded-xs px-1 text-muted-foreground hover:bg-hover hover:text-foreground">
              {SCOPES[scope]}
              <Icon icon={ChevronDown} size={12} className="text-icon" />
            </button>
          </MenuTrigger>
          <MenuContent align="start">
            {(Object.keys(SCOPES) as Scope[]).map((one) => (
              <MenuCheckItem key={one} checked={one === scope} onSelect={() => (setScope(one), setBack(0))}>
                {SCOPES[one]}
              </MenuCheckItem>
            ))}
          </MenuContent>
        </Menu>
        <span className="grow empty:hidden">
          {pattern && whole === 'failed' && "Couldn't load earlier messages · "}
          {pattern && whole !== 'reading' && scope === 'all' && kinds.map(counted).join(' · ')}
          {pattern && whole !== 'reading' && scope !== 'all' && !matches.length && kinds.length > 0 && (
            <>
              No matches here ·{' '}
              {kinds.map((one) => (
                <button key={one.kind} type="button" className="mr-2 text-muted-foreground hover:underline" onClick={() => (setScope(one.kind), setBack(0))}>
                  {counted(one)}
                </button>
              ))}
            </>
          )}
        </span>
        <button type="button" className="focus-ring ml-auto shrink-0 rounded-sm px-1 text-muted-foreground hover:underline" onClick={() => openOverlay('palette', { query })}>
          Search all sessions…
        </button>
      </div>
    </div>
  )
}
