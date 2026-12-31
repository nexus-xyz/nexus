import { useEffect, useState, type ReactNode } from 'react'
import { Bell, Copy, FolderPlus, Inbox, Monitor, Moon, Palette, Pause, Play, Plus, Search, Settings, SquarePen, Sun, Trash2 } from 'lucide-react'
import type { LimitLeft } from '@/lib/limits'
import { notify } from '@/models/notices'
import {
  Avatar,
  Badge,
  Button,
  Checkbox,
  ContextMenu,
  ContextMenuItem,
  Dialog,
  EmptyState,
  FieldLabel,
  Icon,
  IconButton,
  Input,
  Keys,
  ListHead,
  ListRow,
  Menu,
  MenuCheckItem,
  MenuContent,
  MenuItem,
  MenuLabel,
  MenuPick,
  MenuSeparator,
  MenuTrigger,
  Mention,
  MentionDot,
  MentionFileIcon,
  Passes,
  PassTile,
  Popover,
  PopoverContent,
  PopoverTrigger,
  PortalContainerProvider,
  Select,
  Sheet,
  Skeleton,
  Spinner,
  type Status,
  ROW_TEXT,
  StatusMark,
  Switch,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  Textarea,
  ViewBar,
  Tooltip,
  SplitButton,
} from '@/ui'
import { ConnectorGrid, ConnectorTile } from '@/features/org'
import { Markdown } from '@/ui/Markdown'
import { LimitBars, Meter } from '@/ui/Meter'
import { Moving, Pickers } from './Moving'

// Every ui/ part in light and dark, side by side: View › Gallery in a dev build, or `npm run shots gallery`. Add a
// section when you add a part.

/** One step of the play control. */
const STEP = 1100

export function Gallery() {
  const [beat, setBeat] = useState(0)
  const [playing, setPlaying] = useState(false)
  useEffect(() => {
    if (!playing) return
    const timer = setInterval(() => setBeat((n) => n + 1), STEP)
    return () => clearInterval(timer)
  }, [playing])
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <ViewBar border>
        <h1 className="text-sm font-medium text-foreground">Gallery</h1>
        <span className="text-xs text-faint">every part of ui/, in light and dark</span>
        <span className="flex-1" />
        <Button size="sm" variant="ghost" onClick={() => setBeat((n) => n + 1)}>
          Step
        </Button>
        <Button size="sm" icon={playing ? Pause : Play} onClick={() => setPlaying(!playing)}>
          {playing ? 'Pause' : 'Play motion'}
        </Button>
      </ViewBar>
      <div className="grid min-h-0 flex-1 grid-cols-2">
        <Pane scheme="light" beat={beat} />
        <Pane scheme="dark" beat={beat} />
      </div>
    </div>
  )
}

function Pane({ scheme, beat }: { scheme: 'light' | 'dark'; beat: number }) {
  const [portal, setPortal] = useState<HTMLDivElement | null>(null)
  return (
    <div data-gallery-pane={scheme} style={{ colorScheme: scheme }} className="scroll-y relative min-h-0 bg-background text-foreground">
      <PortalContainerProvider container={portal}>
        <Moving beat={beat} />
        <Sections />
      </PortalContainerProvider>
      <div ref={setPortal} style={{ colorScheme: scheme }} className="text-foreground" />
    </div>
  )
}

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-3 border-b border-border px-6 py-5">
      <h2 className="text-xs font-medium text-faint">{title}</h2>
      {children}
    </section>
  )
}

const Row = ({ children }: { children: ReactNode }) => <div className="flex flex-wrap items-center gap-2">{children}</div>

const MARKS: Status[] = ['running', 'you', 'unread', 'failed', 'asleep', 'background', 'backgroundUnread', 'scheduled', 'scheduledUnread']

const LIMITS: LimitLeft[] = [
  { name: '5 hours', left: 62, used: 38, low: false, resets: 'today at 5:20 PM', back: '5:20 PM' },
  { name: 'Week', left: 9, used: 91, low: true, resets: 'Mon at 9:00 AM', back: 'Mon' },
  { name: 'Week · Fable', left: 0, used: 100, low: true, resets: 'Mon at 9:00 AM', back: 'Mon' },
]

const SAMPLE = `Here is the **plan**, with \`inline code\`:

1. Read the failing test
2. Fix the race in \`login.ts\`

\`\`\`ts
export const retry = (n: number) => n > 0
\`\`\``

function Sections() {
  const [sw, setSw] = useState(true)
  const [cb, setCb] = useState(true)
  const [sel, setSel] = useState('opus')
  const [dialog, setDialog] = useState(false)
  const [sheet, setSheet] = useState(false)
  const [theme, setTheme] = useState('system')
  return (
    <>
      <Section title="Button">
        <Row>
          <Button variant="primary">Primary</Button>
          <Button>Secondary</Button>
          <Button variant="ghost">Ghost</Button>
          <Button variant="danger" icon={Trash2}>
            Delete
          </Button>
          <SplitButton variant="primary" more="More ways to commit" menu={<MenuItem>Commit & push</MenuItem>}>
            Commit
          </SplitButton>
        </Row>
        <Row>
          <Button size="sm" variant="primary" icon={Plus}>
            Small
          </Button>
          <Button size="sm" loading>
            Loading
          </Button>
          <Button disabled>Disabled</Button>
          <Button size="sm">Small</Button>
        </Row>
      </Section>
      <Section title="IconButton · Tooltip · Keys">
        <Row>
          <IconButton icon={SquarePen} label="New session" shortcut={['⌘', 'N']} />
          <IconButton icon={Search} label="Search" />
          <IconButton icon={Settings} label="Settings" active />
          <IconButton icon={Plus} label="Small" size="sm" />
          <Tooltip label="Always open" shortcut={['⌘', 'K']} open side="right">
            <span className="text-sm text-muted-foreground">Tooltip</span>
          </Tooltip>
          <span className="flex-1" />
          <Keys caps={['⌘', 'N']} />
          <Keys small caps={['Ctrl', 'B']} />
          <Keys quiet caps={['⌘', '⇧', 'N']} />
        </Row>
      </Section>
      <Section title="Input · Textarea · Select">
        <FieldLabel label="Project name" hint="Shown in the sidebar.">
          <Input placeholder="my-project" defaultValue="nexus-desktop" />
        </FieldLabel>
        <Input placeholder="Invalid field" aria-invalid />
        <Input unit="$" aria-label="Amount" defaultValue="25" />
        <Textarea placeholder="Describe the change" />
        <Select
          label="Model"
          value={sel}
          onValueChange={setSel}
          options={[
            { value: 'opus', label: 'Opus 5.6' },
            { value: 'sonnet', label: 'Sonnet 5.6' },
            { value: 'haiku', label: 'Haiku 5.5' },
          ]}
        />
      </Section>
      <Section title="Switch · Checkbox">
        <Row>
          <Switch checked={sw} onCheckedChange={setSw} label="Keep agents running" />
          <Switch checked={false} onCheckedChange={() => {}} label="Off" />
          <Switch checked disabled onCheckedChange={() => {}} label="Disabled" />
          <Checkbox checked={cb} onCheckedChange={setCb} label="Checked" />
          <Checkbox checked={false} onCheckedChange={() => {}} label="Unchecked" />
          <Checkbox checked="indeterminate" onCheckedChange={() => {}} label="Mixed" />
        </Row>
      </Section>
      <Pickers />
      <Section title="Menu · ContextMenu · Popover">
        <Row>
          <Menu>
            <MenuTrigger asChild>
              <Button>Open menu</Button>
            </MenuTrigger>
            <MenuContent>
              <MenuLabel>Appearance</MenuLabel>
              {['system', 'light', 'dark'].map((t) => (
                <MenuCheckItem key={t} checked={theme === t} mark={<Icon icon={t === 'dark' ? Moon : Sun} size={14} />} detail={t === 'system' ? 'Follows this computer' : undefined} onSelect={() => setTheme(t)}>
                  {t[0]!.toUpperCase() + t.slice(1)}
                </MenuCheckItem>
              ))}
              <MenuPick
                icon={Palette}
                label="Theme"
                value={theme}
                options={[
                  { value: 'system', label: 'Match the system', icon: Monitor },
                  { value: 'light', label: 'Light', icon: Sun },
                  { value: 'dark', label: 'Dark', icon: Moon },
                ]}
                onPick={setTheme}
              />
              <MenuSeparator />
              <MenuItem icon={Copy} keys={['⌘', 'C']}>
                Copy link
              </MenuItem>
              <MenuItem icon={Trash2} destructive>
                Delete
              </MenuItem>
              <MenuItem disabled>Disabled</MenuItem>
            </MenuContent>
          </Menu>
          <ContextMenu content={<ContextMenuItem icon={Copy}>Copy</ContextMenuItem>}>
            <span className="rounded-sm px-3 py-1.5 text-sm text-muted-foreground ring-1 ring-border ring-dashed">Right-click me</span>
          </ContextMenu>
          <Popover>
            <PopoverTrigger asChild>
              <Button>Popover</Button>
            </PopoverTrigger>
            <PopoverContent>A floating panel for richer content.</PopoverContent>
          </Popover>
        </Row>
      </Section>
      <Section title="Dialog · Sheet · Toast">
        <Row>
          <Button onClick={() => setDialog(true)}>Dialog</Button>
          <Button onClick={() => setSheet(true)}>Sheet</Button>
          <Button onClick={() => notify('Session archived', { description: 'Find it under Archived.', tone: 'success' })}>Toast</Button>
        </Row>
        <Dialog
          open={dialog}
          onOpenChange={setDialog}
          title="Delete this session?"
          description="Its worktree and transcript are removed from this computer."
          cancel="Cancel"
          footer={
            <Button variant="danger" onClick={() => setDialog(false)}>
              Delete
            </Button>
          }
        />
        <Sheet open={sheet} onOpenChange={setSheet} title="Session details">
          <p className="text-sm text-muted-foreground">Side panel content.</p>
        </Sheet>
      </Section>
      <Section title="Tabs">
        <Tabs panels defaultValue="changes">
          <TabsList>
            <TabsTrigger value="changes">Changes</TabsTrigger>
            <TabsTrigger value="files">Files</TabsTrigger>
            <TabsTrigger value="terminal">Terminal</TabsTrigger>
          </TabsList>
          <TabsContent value="changes" className="pt-2 text-sm text-muted-foreground">
            3 files changed
          </TabsContent>
        </Tabs>
        <Tabs defaultValue="files">
          <TabsList bar>
            <TabsTrigger value="changes">Changes</TabsTrigger>
            <TabsTrigger value="files">Files</TabsTrigger>
            <TabsTrigger value="terminal">Terminal</TabsTrigger>
          </TabsList>
        </Tabs>
      </Section>
      <Section title="ListRow · StatusMark · Badge · Avatar">
        <div className="w-64 rounded-lg bg-sidebar p-2 shadow-panel ring-1 ring-ring-panel">
          <ListHead action={<IconButton icon={Plus} label="New project" size="sm" />}>Projects</ListHead>
          <ListRow icon={Inbox} label="Inbox" trailing={<Badge>{3}</Badge>} />
          <ListRow icon={FolderPlus} label="Selected row" selected />
          {MARKS.map((mark) => (
            <ListRow key={mark} label={mark} quiet indent={ROW_TEXT} trailing={<StatusMark mark={mark} />} />
          ))}
        </div>
        <Row>
          <Badge>{7}</Badge>
          <Badge>{120}</Badge>
          <Badge tone="info">Beta</Badge>
          <Badge tone="success">Merged</Badge>
          <Badge tone="warning">Paused</Badge>
          <Badge tone="danger">Failed</Badge>
          <Avatar name="Sam Example" />
          <Avatar name="Acme Labs" square size={20} />
          <Spinner />
        </Row>
      </Section>
      <Section title="Mention · MentionDot">
        <p className="text-base text-foreground">
          Compare <Mention lead={<MentionDot tone="working" />} onClick={() => {}}>Add a dark theme</Mention> with <Mention lead={<MentionDot tone="waiting" />}>Pick a date library</Mention>,{' '}
          <Mention lead={<MentionDot tone="failed" />}>Move the docs build</Mention>, <Mention lead={<MentionDot tone="idle" />}>Write descriptions</Mention>, <Mention lead={<MentionFileIcon />}>login.ts</Mention> and{' '}
          <Mention lead={<MentionFileIcon folder />}>auth/</Mention>.
        </p>
      </Section>
      <Section title="ConnectorTile · ConnectorGrid">
        <ConnectorGrid>
          <ConnectorTile
            id="github"
            name="GitHub"
            purpose="Repositories, pull requests and issues."
            detail="sam@example.com"
            status={{ text: 'Connected', tone: 'success' }}
            action={<Button size="sm">Manage</Button>}
            open={() => notify('Opened GitHub')}
          />
          <ConnectorTile
            id="slack"
            name="Slack"
            purpose="Channels and messages."
            detail="2 accounts"
            status={{ text: 'Reconnect needed', tone: 'warning' }}
            action={<Button size="sm">Reconnect</Button>}
            open={() => notify('Opened Slack')}
          />
          <ConnectorTile
            id="google-workspace"
            name="Google Workspace Directory and Contacts"
            purpose="Sync users, groups and shared contacts across every workspace."
            detail="sam.rivera.with.a.long.address@home.example"
            status={{ text: "Couldn't check access", tone: 'neutral' }}
            open={() => notify('Opened Google Workspace')}
          />
          <ConnectorTile
            id="local-files"
            name="Local files"
            drawn="M12 3 21 20H3L12 3Z"
            open={() => notify('Opened Local files')}
          />
        </ConnectorGrid>
      </Section>
      <Section title="Passes · PassTile">
        <div className="w-full">
          <PassTile label="An offer" title="Give a month, get a month" theirs="Your friend" plan="Plus">
            <p className="mt-1.5 text-base text-muted-foreground">Your friend gets a month of Plus free.</p>
          </PassTile>
        </div>
        <Passes plan="Plus" className="text-[7px]" />
      </Section>
      <Section title="LimitBars · Meter (what is used)">
        <LimitBars of={LIMITS} />
        <LimitBars of={LIMITS.slice(0, 2)} className="max-w-80" />
        <Meter {...LIMITS[1]!} className="max-w-80" />
      </Section>
      <Section title="Skeleton (shows after 300 ms) · EmptyState">
        <div className="flex flex-col gap-3.5">
          <Skeleton width="70%" />
          <Skeleton width="92%" />
          <Skeleton width="55%" />
        </div>
        <EmptyState icon={Bell} title="No notifications" description="Mentions, reviews and finished sessions show up here." action={<Button size="sm">Open settings</Button>} />
      </Section>
      <Section title="Markdown">
        <Markdown text={SAMPLE} />
      </Section>
      <Section title="Type scale">
        <div className="flex flex-col gap-1 text-foreground">
          <span className="text-xl">Title 24 · What should we build?</span>
          <span className="text-lg">Heading 20</span>
          <span className="text-md">Large 16</span>
          <span className="text-base">Body 14 · the default text size</span>
          <span className="text-sm text-secondary">Small 13 · rows and controls</span>
          <span className="text-xs text-muted-foreground">Caption 12 · hints</span>
          <span className="font-mono text-sm">Geist Mono 13 · npm run typecheck</span>
        </div>
      </Section>
      <Section title="Colors">
        <div className="grid grid-cols-4 gap-2">
          {['background', 'sidebar', 'surface', 'card', 'menu', 'well', 'muted', 'field', 'hover', 'selected', 'primary', 'working', 'waiting', 'success', 'warning', 'destructive', 'info', 'border'].map((c) => (
            <div key={c} className="flex flex-col gap-1">
              <div className="h-8 rounded-sm ring-1 ring-border" style={{ background: `var(--color-${c})` }} />
              <span className="text-xs text-muted-foreground">{c}</span>
            </div>
          ))}
        </div>
      </Section>
    </>
  )
}
