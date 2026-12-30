import { type ReactNode, useState } from 'react'
import { Bot, Check, Copy, Pin, Sparkles, SquareTerminal } from 'lucide-react'
import { AgentMark, AnimatedList, Badge, Button, Chevron, Collapse, Grows, HoverCard, HoverCardFrame, HoverCardTitle, Icon, IconButton, ListRow, Loaded, MarkStack, PickerLabel, PickerList, PickerRow, Popover, PopoverContent, PopoverTrigger, ProjectIcon, ROW_TEXT, RunDown, RunMark, SearchRow, Segmented, Skeleton, StatusMark, Swap, Switch } from '@/ui'
import { ServiceGlyph } from '@/ui/ServiceMark'
import { agentName } from '@/lib/format'

// What moves, driven by the play control: each beat changes every part once.

const Box = ({ title, children }: { title: string; children: ReactNode }) => (
  <div className="flex min-w-0 flex-col gap-2" data-moving={title}>
    <span className="text-xs text-faint">{title}</span>
    {children}
  </div>
)

const ORDERS = [
  ['Refactor the settings page', 'Add a dark theme', 'Migrate the build'],
  ['Add a dark theme', 'Refactor the settings page', 'Migrate the build'],
  ['Add a dark theme', 'Fix the login redirect', 'Refactor the settings page', 'Migrate the build'],
  ['Add a dark theme', 'Fix the login redirect', 'Migrate the build'],
]
const SERVICES = ['Linear', 'GitHub', 'Slack', 'Sentry']
const VIEWS = ['unified', 'split', 'file'] as const

export function Moving({ beat }: { beat: number }) {
  const [own, setOwn] = useState<{ beat: number; view: (typeof VIEWS)[number] }>()
  const [open, setOpen] = useState<{ beat: number; open: boolean }>()
  const view = own?.beat === beat ? own.view : VIEWS[beat % 3]!
  const unfolded = open?.beat === beat ? open.open : beat % 2 === 0
  const on = beat % 2 === 1
  return (
    <section className="grid grid-cols-2 gap-5 border-b border-border px-6 py-5">
      <Box title="Segmented">
        <Segmented label="View" value={view} onValueChange={(next) => setOwn({ beat, view: next })} options={VIEWS.map((value) => ({ value, label: value }))} className="self-start" />
      </Box>
      <Box title="Popover">
        <Popover open={on}>
          <PopoverTrigger asChild>
            <Button className="self-start">Opens on each beat</Button>
          </PopoverTrigger>
          <PopoverContent className="w-52">It grows from its button.</PopoverContent>
        </Popover>
      </Box>
      <Box title="Collapse">
        <div className="rounded-md bg-sidebar p-1.5">
          <button type="button" aria-expanded={unfolded} onClick={() => setOpen({ beat, open: !unfolded })} className="transition-state flex h-row w-full items-center gap-2.5 rounded-control px-2.5 text-sm font-medium hover:bg-hover">
            <Icon icon={ProjectIcon} className="text-icon" />
            <span className="flex-1 text-left">nexus</span>
            <Chevron open={unfolded} className="text-faint" />
          </button>
          <Collapse open={unfolded}>
            <ListRow label="Fix gateway handle lookup" quiet indent={ROW_TEXT} trailing={<StatusMark mark="running" />} />
            <ListRow label="Docs sweep" quiet indent={ROW_TEXT} />
          </Collapse>
          <ListRow icon={ProjectIcon} label="website" emphasis />
        </div>
      </Box>
      <Box title="AnimatedList">
        <AnimatedList as="ul" ground="var(--color-sidebar)" className="rounded-md bg-sidebar p-1.5">
          {ORDERS[beat % ORDERS.length]!.map((name) => (
            <li key={name}>
              <ListRow label={name} />
            </li>
          ))}
        </AnimatedList>
      </Box>
      <Box title="Swap">
        <div className="flex items-center gap-2 text-sm">
          <Swap of={beat} className="tabular-nums">
            {beat}
          </Swap>
          <Badge>{3 + (beat % 4)}</Badge>
          <Button size="sm">
            <Swap of={on}>
              <Icon icon={on ? Check : Copy} size={14} className="mr-1.5" />
              {on ? 'Copied' : 'Copy'}
            </Swap>
          </Button>
          <Switch checked={on} onCheckedChange={() => {}} label="Follows the beat" />
          <IconButton icon={Sparkles} label="Reads again" busy={on} />
        </div>
      </Box>
      <Box title="Grows · MarkStack · RunMark">
        <Grows of={beat % 4} className="rounded-md bg-card p-1 shadow-panel">
          <div className="flex h-8 items-center gap-2.5 px-2 text-sm">
            <MarkStack marks={SERVICES.slice(0, 1 + (beat % 4)).map((id) => ({ id, mark: <ServiceGlyph id={id} name={id} size="size-3" /> }))} />
            <Swap of={beat % 4} line soft>
              Used {1 + (beat % 4)} {beat % 4 ? 'services' : 'service'}
            </Swap>
            <Chevron end open className="text-faint" />
          </div>
          {SERVICES.slice(0, 1 + (beat % 4)).map((id, at) => (
            <div key={id} className="animate-fade flex h-7 items-center gap-2.5 px-2.5 text-sm">
              <ServiceGlyph id={id} name={id} size="size-3.5" />
              <span className="flex-1">{id}</span>
              <RunMark run={at < beat % 4 ? 'done' : 'running'} />
            </div>
          ))}
        </Grows>
      </Box>
      <Box title="Loaded · RunDown">
        <Loaded ready={on} placeholder={<Skeleton width="70%" className="my-1" />}>
          <span className="text-sm">What was read</span>
        </Loaded>
        <RunDown key={beat} ms={1000} />
      </Box>
    </section>
  )
}

const MODELS = [
  { id: 'opus', name: 'Opus 5.6' },
  { id: 'sonnet', name: 'Sonnet 5.6' },
  { id: 'haiku', name: 'Haiku 5.5', detail: 'Needs access' },
  { id: 'fable', name: 'Fable 5.2' },
]

export function Pickers() {
  const [active, setActive] = useState('sonnet')
  const [picked, setPicked] = useState('opus')
  return (
    <section className="flex flex-col gap-3 border-b border-border px-6 py-5">
      <h2 className="text-xs font-medium text-faint">SearchRow · PickerList · PickerRow · HoverCard</h2>
      <div className="flex items-start gap-4">
        <div className="flex w-72 flex-col overflow-hidden rounded-md bg-menu shadow-pop ring-1 ring-ring-menu" data-moving="Picker">
          <SearchRow aria-label="Search models" placeholder="Search models" />
          <PickerList aria-label="Models">
            <PickerLabel>Pinned</PickerLabel>
            {MODELS.map(({ id, name, detail }) => (
              <PickerRow key={id} mark={<Icon icon={id === 'fable' ? SquareTerminal : Bot} />} label={name} detail={detail} active={active === id} checked={picked === id} onPointerMove={() => setActive(id)} onClick={() => setPicked(id)} />
            ))}
          </PickerList>
        </div>
        {/* Two lists side by side: the one that is not in use rests. A row has its own small button while it is active. */}
        <div className="flex w-96 flex-col overflow-hidden rounded-md bg-menu shadow-pop ring-1 ring-ring-menu">
          <div className="flex">
            <PickerList aria-label="Agents" resting className="w-40 border-r border-border">
              {['claude', 'codex', 'grok', 'opencode', 'none'].map((agent) => (
                <PickerRow key={agent} mark={<AgentMark of={agent} />} label={agent === 'none' ? 'No mark' : agentName(agent)} active={agent === 'claude'} checked={agent === 'claude'} />
              ))}
            </PickerList>
            <PickerList aria-label="Its models" className="flex-1">
              {MODELS.map(({ id, name }) => (
                <PickerRow key={id} label={name} active={active === id} checked={picked === id} onPointerMove={() => setActive(id)} onClick={() => setPicked(id)} action={<IconButton icon={Pin} size="sm" label="Pin" />} />
              ))}
            </PickerList>
          </div>
          <div className="flex border-t border-border px-3.5 py-2">
            <Segmented size="sm" label="Model" value={picked} onValueChange={setPicked} options={MODELS.map(({ id, name }) => ({ value: id, label: name }))} />
          </div>
        </div>
        <div className="flex flex-col gap-2">
          <HoverCard card={() => 'What a row says when the pointer rests on it.'}>
            <span className="text-sm text-muted-foreground">Rest here</span>
          </HoverCard>
          {/* The next one opens at once, in the first one's place. */}
          <HoverCard
            className=""
            card={() => (
              <HoverCardFrame
                head={<HoverCardTitle age="2h">Refactor the settings page</HoverCardTitle>}
                foot={
                  <>
                    <span className="text-faint">Checked just now</span>
                    <Button size="sm">Open pull request</Button>
                  </>
                }
              >
                {Array.from({ length: 24 }, (_, i) => (
                  <p key={i}>A line of the body, which scrolls between the head and the foot.</p>
                ))}
              </HoverCardFrame>
            )}
          >
            <span className="text-sm text-muted-foreground">And here, for a card with a head and a foot</span>
          </HoverCard>
        </div>
      </div>
    </section>
  )
}
