import { useQuery } from '@tanstack/react-query'
import type { Bot } from '@shared/rest/bots'
import { useAccess } from '@/models/access'
import { writeDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { showHidden } from '@shared/links'
import { Button, Icon } from '@/ui'
import { BotMark } from '../Facet'
import { KIND_ICONS } from '../KindMenu'
import { examplesFor } from '../rules/hello'

/** What a bot said when it was made: the first line of its chat. `examples`: it waits for the person to say what it does. */
export function Hello({ bot, examples }: { bot: Bot; examples: boolean }) {
  return (
    <article aria-label={`${bot.name} says`} className="flex flex-col items-start gap-3">
      <BotMark bot={bot} size={28} className="text-foreground" />
      <p className="selectable text-base break-words text-foreground">{showHidden(bot.greeting!)}</p>
      {examples && <Examples draft={`bot:${bot.id}`} />}
    </article>
  )
}

/** A press puts one in the message box, to change and send. */
function Examples({ draft }: { draft: string }) {
  const { can, features } = useAccess()
  const own = can('connections.manage_own')
  const accounts = useQuery({ queryKey: ['connections', 'mine'], queryFn: () => call('connections.list'), enabled: own, retry: false })
  // They wait for the list, so that none changes under the pointer.
  if (own && accounts.isPending) return null
  return (
    <div role="group" aria-label="Examples" className="-mx-2 flex max-w-full animate-fade flex-col items-start">
      {examplesFor(accounts.data ?? [], !!features.botSetup).map(({ line, connector }) => (
        <button key={line} type="button" onClick={() => writeDraft(draft, line)} className="focus-ring transition-state min-h-8 rounded-control px-2 py-1 flex items-center gap-2 text-left text-sm text-pretty text-muted-foreground hover:bg-hover hover:text-foreground">
          {KIND_ICONS[connector ?? ''] && <Icon icon={KIND_ICONS[connector ?? '']!} size={14} />}
          {line}
        </button>
      ))}
    </div>
  )
}

/** Under the answer to its question: what the bot can't do by itself, whatever its reply says. It goes with the first trigger. */
export function NoTrigger({ bot }: { bot: Bot }) {
  return (
    <div role="note" aria-label={`${bot.name} has no trigger`} className="flex animate-fade flex-col items-start gap-2.5 pt-3.5">
      <p className="text-base text-pretty text-foreground">I saved that as my instructions. I can&apos;t set a schedule by myself yet, so I work when you message me or press Run now. To have me start on my own, add a trigger.</p>
      <Button size="sm" onClick={() => navigate('bot', { bot: bot.id, tab: 'overview' })}>
        Add trigger
      </Button>
    </div>
  )
}
