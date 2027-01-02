import { useEffect } from 'react'
import { Building2, Ellipsis, Pause, Play } from 'lucide-react'
import type { Bot } from '@shared/rest/bots'
import { navigate, replaceRoute } from '@/models/navigation'
import { useNexusThere } from '@/models/nexusState'
import { useAccess } from '@/models/access'
import { Slot } from '@/models/registry/Slot'
import { cn } from '@/lib/cn'
import { Button, EmptyState, Icon, IconButton, Loaded, Menu, MenuContent, MenuTrigger, Skeleton, Tabs, TabsList, TabsTrigger, Tooltip, ViewBar } from '@/ui'
import { pauseBot, useActing, useAdmin, useBot, useRenamingBot } from '../api'
import { BotItems } from '../BotMenu'
import { BotMark } from '../Facet'
import { RenameBot } from '../RenameBot'
import { canChange, menuOf, resumeBlocked } from '../rules/bots'
import { Chat } from './Chat'
import { HistoryTab } from './HistoryTab'
import { Overview } from './Overview'
import { RunButton } from './RunButton'
import { useBotWorkbench } from './workbench'

const TABS = { chat: ['Chat', Chat], overview: ['Overview', Overview], history: ['History', HistoryTab] } as const
type Tab = keyof typeof TABS

/** One bot: its chat, what wakes it, and what it did. */
export function BotPage({ bot: id, tab = 'chat' }: { bot: string; tab?: string }) {
  const { data: bot, error, refetch } = useBot(id)
  const shown: Tab = tab in TABS ? (tab as Tab) : 'chat'
  const Shown = TABS[shown][1]
  // Nexus has one page and one Pause, not those of its entry in Gateway's list.
  const own = useNexusThere() && !!bot?.nexus
  useEffect(() => void (own && replaceRoute('nexus')), [own])
  if (own) return <ViewBar border />
  if (!bot)
    return (
      <>
        <ViewBar border />
        <Loaded ready={bot === null || !!error} placeholder={<Waiting />} className="flex min-h-0 flex-1 items-center justify-center">
          {bot === null ? <EmptyState title="This bot isn't available" description="It was deleted, or it belongs to another organization." /> : <EmptyState title="Couldn't load this bot" action={<Button size="sm" onClick={() => void refetch()}>Try again</Button>} />}
        </Loaded>
      </>
    )
  return (
    <>
      <Head bot={bot} tab={shown} />
      <Shown key={bot.id} bot={bot} />
    </>
  )
}

const Waiting = () => (
  <div role="status" aria-label="Loading the bot">
    <Skeleton width={160} />
  </div>
)

function Head({ bot, tab }: { bot: Bot; tab: Tab }) {
  const { orgName } = useAccess()
  const admin = useAdmin()
  const renaming = useRenamingBot((s) => s.bot === bot.id)
  const acting = useActing((s) => !!s[bot.id])
  const blocked = bot.paused ? resumeBlocked(bot.pausedReason) : undefined
  const session = useBotWorkbench(bot)
  const pause = (
    <Button size="sm" variant="ghost" className="@max-[560px]:size-7 @max-[560px]:px-0" icon={bot.paused ? Play : Pause} disabled={acting || !!blocked} onClick={() => void pauseBot(bot, !bot.paused)}>
      <span className="@max-[560px]:sr-only">{bot.paused ? 'Resume' : 'Pause'}</span>
    </Button>
  )
  return (
    <div className="@container shrink-0">
      <ViewBar border>
        <BotMark bot={bot} size={20} className="text-foreground @max-[560px]:hidden" />
        <div className="flex min-w-0 flex-1 items-center gap-2">
          {renaming ? (
            <span className="no-drag w-60">
              <RenameBot bot={bot} className="h-7!" />
            </span>
          ) : (
            <h1 className="min-w-0 truncate text-row font-semibold text-foreground" onDoubleClick={() => canChange(bot, admin) && !bot.nexus && useRenamingBot.setState({ bot: bot.id })}>
              {bot.name}
            </h1>
          )}
          {bot.owner === 'company' && (
            <Tag className="phone:hidden">
              <Icon icon={Building2} size={12} /> <span className="@max-[640px]:hidden">{orgName || 'Company'} bot</span>
            </Tag>
          )}
          {bot.paused && <Tag>Paused</Tag>}
        </div>
        <div className="no-drag flex shrink-0 items-center gap-1">
          <span className="flex @max-[640px]:hidden">
            <PageTabs bot={bot.id} tab={tab} />
          </span>
          {canChange(bot, admin) && <RunButton bot={bot} compact />}
          {canChange(bot, admin) &&
            (blocked ? (
              <Tooltip label={blocked}>
                <span tabIndex={0}>{pause}</span>
              </Tooltip>
            ) : (
              pause
            ))}
          {menuOf(bot, admin, true).length > 0 && (
            <Menu>
              <MenuTrigger asChild>
                <IconButton icon={Ellipsis} label={`More for ${bot.name}`} tooltip={false} />
              </MenuTrigger>
              <MenuContent align="end">
                <BotItems bot={bot} inHead />
              </MenuContent>
            </Menu>
          )}
          {/* The terminals and the side pane of the session it works in, as on a session's page. */}
          {session && <Slot name="bot.header" session={session} />}
        </div>
      </ViewBar>
      {/* A phone's bar has no room for the tabs and the bot's buttons: the tabs stand under it. */}
      <div className="hidden justify-center border-b border-border py-1.5 @max-[640px]:flex">
        <PageTabs bot={bot.id} tab={tab} />
      </div>
    </div>
  )
}

const PageTabs = ({ bot, tab }: { bot: string; tab: Tab }) => (
  <Tabs className="no-drag" activationMode="manual" value={tab} onValueChange={(next) => navigate('bot', { bot, tab: next })}>
    <TabsList bar>
      {Object.entries(TABS).map(([key, [label]]) => (
        <TabsTrigger key={key} value={key}>
          {label}
        </TabsTrigger>
      ))}
    </TabsList>
  </Tabs>
)

const Tag = ({ children, className }: { children: React.ReactNode; className?: string }) => <span className={cn('flex h-5 shrink-0 items-center gap-1 rounded-sm bg-well px-1.5 text-xs text-muted-foreground', className)}>{children}</span>
