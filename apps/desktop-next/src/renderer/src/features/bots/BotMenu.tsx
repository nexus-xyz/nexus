import { ExternalLink, Pause, Pencil, Play, RotateCcw, Trash2 } from 'lucide-react'
import { Fragment } from 'react'
import type { Bot, Run } from '@shared/rest/bots'
import { confirm } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { queryClient } from '@/services/query'
import { ContextMenuItem, ContextMenuSeparator, MenuItem, MenuSeparator } from '@/ui'
import { deleteBot, pauseBot, useAdmin, useRenamingBot } from './api'
import { mayStartFresh, startFresh } from './page/chatRuns'
import { deleteText, type MenuRow, menuOf, resumeBlocked } from './rules/bots'

const ROWS = {
  open: { icon: ExternalLink, label: 'Open' },
  rename: { icon: Pencil, label: 'Rename' },
  pause: { icon: Pause, label: 'Pause' },
  resume: { icon: Play, label: 'Resume' },
  fresh: { icon: RotateCcw, label: 'Start fresh…' },
  delete: { icon: Trash2, label: 'Delete…' },
} as const

/** One that runs counts more than one that waits behind it: it is what stops. */
const newest = (bot: string) => {
  const runs = queryClient.getQueryData<Run[]>(['bot-runs', bot])
  return (runs?.find(({ status }) => status === 'running') ?? runs?.[0])?.status
}

/** What a right click and "…" offer for a bot. `inHead`: Pause has a button beside it there. */
export function BotItems({ bot, context, inHead }: { bot: Bot; context?: boolean; inHead?: boolean }) {
  const admin = useAdmin()
  const { orgName } = useAccess()
  const [Item, Line] = context ? [ContextMenuItem, ContextMenuSeparator] : [MenuItem, MenuSeparator]
  const run: Record<MenuRow, () => void> = {
    open: () => navigate('bot', { bot: bot.id }),
    rename: () => useRenamingBot.setState({ bot: bot.id }),
    pause: () => void pauseBot(bot, true),
    resume: () => void pauseBot(bot, false),
    fresh: () =>
      confirm({
        title: `Start fresh with “${bot.name}”?`,
        body: 'The bot forgets this conversation, and your next message starts a new one. Its runs stay in History.',
        action: 'Start fresh',
        run: () => startFresh(bot),
      }),
    delete: () =>
      confirm({
        title: `Delete “${bot.name}”?`,
        body: deleteText(bot, newest(bot.id), orgName),
        action: 'Delete',
        danger: true,
        // The row leaves at once, and a refusal is a notice.
        run: () => (void deleteBot(bot), Promise.resolve()),
      }),
  }
  return menuOf(bot, admin, inHead, inHead && mayStartFresh(bot.id)).map((group, at) => (
    <Fragment key={group[0]}>
      {at > 0 && <Line />}
      {group.map((row) => {
        const why = row === 'resume' ? resumeBlocked(bot.pausedReason) : undefined
        return (
          <Item key={row} icon={ROWS[row].icon} destructive={row === 'delete'} disabled={!!why} detail={why} movesFocus={row === 'rename' || row === 'delete' || row === 'fresh'} onSelect={run[row]}>
            {ROWS[row].label}
          </Item>
        )
      })}
      {context && group.includes('resume') && resumeBlocked(bot.pausedReason) && <p className="max-w-60 px-2 pb-1.5 text-xs text-muted-foreground">{resumeBlocked(bot.pausedReason)}</p>}
    </Fragment>
  ))
}
