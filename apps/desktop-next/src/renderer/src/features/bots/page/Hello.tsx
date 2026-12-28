import { useQuery } from '@tanstack/react-query'
import type { Bot } from '@shared/rest/bots'
import { useAccess } from '@/models/access'
import { writeDraft } from '@/models/drafts'
import { call } from '@/services/platform'
import { showHidden } from '@shared/links'
import { BotMark } from '../Facet'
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
      {examplesFor(accounts.data ?? [], !!features.botSetup).map((line) => (
        <button key={line} type="button" onClick={() => writeDraft(draft, line)} className="focus-ring transition-state min-h-8 rounded-control px-2 py-1 text-left text-sm text-pretty text-muted-foreground hover:bg-hover hover:text-foreground">
          {line}
        </button>
      ))}
    </div>
  )
}
