import { memo, type ReactNode, useEffect } from 'react'
import { useQueries } from '@tanstack/react-query'
import { Building2, CirclePlus, Ellipsis, Pause, Plus, RotateCw } from 'lucide-react'
import type { Bot } from '@shared/rest/bots'
import { navigate, useRoute } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { useNexusStatus } from '@/models/nexusState'
import { useBotAttention } from '@/models/botAttention'
import { now } from '@/services/core'
import { cn } from '@/lib/cn'
import { AnimatedList, Chevron, Collapse, ContextMenu, Icon, IconButton, ListRow, Menu, MenuContent, MenuTrigger, StatusMark } from '@/ui'
import { runsQuery, useActing, useBots, useRenamingBot } from '../api'
import { BotItems } from '../BotMenu'
import { BotMark } from '../Facet'
import { HeldRows, keepRows, useHeldRows } from '../Held'
import { RenameBot } from '../RenameBot'
import { type BotStatus, groupOf, loudest, rowStatus, STATUS_WORDS } from '../rules/bots'
import { NexusRow } from './NexusRow'

const COMPANY = <Icon icon={Building2} size={12} className="text-faint" />

type Fold = [on: boolean, toggle: () => void]

/** Nexus first, then the person's bots and their company's, under "Needs you". `on`: the organization has bots. `nexus`: the
 * person's Nexus has its agent, and `chats` are its sessions. `folded` and `all` are folds the sidebar keeps. */
export function BotsGroup({ on, nexus, chats, folded: [folded, fold], all: [all, showAll] }: { on: boolean; nexus: boolean; chats: ReactNode; folded: Fold; all: Fold }) {
  const { data: read, isError, refetch } = useBots(on)
  const data = on ? read : undefined
  const { shown, more, fresh, rows } = groupOf(data, all, nexus)
  // Only of the bots that show.
  const states = useQueries({ queries: shown.map(({ id }) => runsQuery(id)), combine: (found) => found.map(({ data }) => data) })
  const watched = useBotAttention((s) => s.news?.bots)
  const status = shown.map((bot, at) => rowStatus(bot, states[at], watched?.find(({ id }) => id === bot.id)?.status, now()))
  // Also the bots past "All bots": one of them can wait on the person.
  const unshown = on ? (watched ?? []).filter(({ id }) => !shown.some((bot) => bot.id === id)).map(({ status }) => status) : []
  const own = useNexusStatus()
  const loud = folded ? loudest([...(nexus ? [own] : []), ...status, ...unshown]) : 'idle'
  const held = useHeldRows() ?? 1
  // What stands here now is the place that the next start holds.
  const settled = !!data || !on
  useEffect(() => void (settled && keepRows(rows)), [settled, rows])
  const make = () => openOverlay('new-bot', {})
  return (
    <section aria-label="Bots" className="mt-1">
      <div className="group/head transition-state relative flex h-row items-center rounded-control hover:bg-hover">
        <button type="button" aria-expanded={!folded} aria-label={loud === 'idle' ? 'Bots' : `Bots, one ${STATUS_WORDS[loud]}`} onClick={fold} className="flex h-full min-w-0 flex-1 items-center gap-2 rounded-control pr-8 pl-2 text-left text-row font-medium text-foreground active:bg-pressed">
          <span className="min-w-0">Bots</span>
          <Chevron open={!folded} className="text-faint opacity-0 group-focus-within/head:opacity-100 group-hover/head:opacity-100 finger:opacity-100" />
          <span className="flex-1" />
          {loud !== 'idle' && loud !== 'paused' && <StatusMark mark={loud} />}
        </button>
        {on && <IconButton icon={Plus} label="New bot" side="right" size="sm" onClick={make} className="absolute right-1 text-faint finger:right-1.5" />}
      </div>
      <Collapse open={!folded}>
        {nexus && <NexusRow status={own} />}
        {nexus && chats}
        {on && !data && !isError ? (
          <HeldRows rows={Math.max(1, held - Number(nexus))} />
        ) : (
          <AnimatedList>
            {shown.map((bot, at) => (
              <BotRow key={bot.id} bot={bot} status={status[at]!} />
            ))}
            {on && !data && isError && <ListRow key="broke" icon={RotateCw} label="Couldn't load. Try again" className="text-faint! hover:text-foreground!" onClick={() => void refetch()} />}
            {fresh && <ListRow key="none" icon={CirclePlus} label="New bot" className="text-faint! hover:text-foreground!" onClick={make} />}
            {more > 0 && <ListRow key="more" icon={Ellipsis} aria-expanded={all} label={all ? 'Fewer bots' : 'All bots'} className="text-faint! hover:text-foreground!" trailing={!all && <span className="text-xs tabular-nums">{more}</span>} onClick={showAll} />}
          </AnimatedList>
        )}
      </Collapse>
    </section>
  )
}

const BotRow = memo(function BotRow({ bot, status }: { bot: Bot; status: BotStatus }) {
  const open = useRoute()
  const picked = open.name === 'bot' && open.params.bot === bot.id
  const renaming = useRenamingBot((s) => s.bot === bot.id)
  const acting = useActing((s) => !!s[bot.id])
  const mark = <BotMark bot={bot} size={16} working={status === 'running'} className={picked ? 'text-foreground' : 'text-icon'} />
  // On its page the name is changed in the head.
  if (renaming && !picked)
    return (
      <div className="flex h-row items-center gap-1 pr-1 pl-2">
        {mark}
        <RenameBot bot={bot} className="h-6.5! px-1!" />
      </div>
    )
  const company = bot.owner === 'company'
  return (
    <ContextMenu content={<BotItems bot={bot} context />}>
      <div className={cn('group/bot relative', acting && 'opacity-60')} aria-busy={acting || undefined}>
        <ListRow
          className="finger:pr-11"
          lead={mark}
          label={bot.name}
          selected={picked}
          aria-label={[bot.name, company && 'company bot', STATUS_WORDS[status]].filter(Boolean).join(', ')}
          onClick={() => navigate('bot', { bot: bot.id })}
          trailing={
            <>
              {company && status !== 'idle' && COMPANY}
              <span className="flex min-w-2.5 shrink-0 justify-end group-focus-within/bot:invisible group-hover/bot:invisible group-has-data-[state=open]/bot:invisible finger:visible!">{status === 'paused' ? <Icon icon={Pause} size={12} className="text-faint" /> : company && status === 'idle' ? COMPANY : <StatusMark mark={status} />}</span>
            </>
          }
        />
        <div className="pointer-events-none absolute top-[5px] right-1 opacity-0 finger:pointer-events-auto finger:inset-y-0 finger:right-1.5 finger:flex finger:items-center finger:opacity-100 group-hover/bot:pointer-events-auto group-hover/bot:opacity-100 focus-within:pointer-events-auto focus-within:opacity-100 has-data-[state=open]:pointer-events-auto has-data-[state=open]:opacity-100">
          <Menu>
            <MenuTrigger asChild>
              <IconButton icon={Ellipsis} label={`More for ${bot.name}`} tooltip={false} size="sm" disabled={acting} />
            </MenuTrigger>
            <MenuContent>
              <BotItems bot={bot} />
            </MenuContent>
          </Menu>
        </div>
      </div>
    </ContextMenu>
  )
})
