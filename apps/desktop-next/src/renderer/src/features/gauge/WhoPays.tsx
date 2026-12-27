import { useQuery } from '@tanstack/react-query'
import { ChevronDown } from 'lucide-react'
import { useAccess } from '@/models/access'
import { keepPayer } from '@/models/payer'
import { call } from '@/services/platform'
import { Icon, Menu, MenuCheckItem, MenuContent, MenuTrigger } from '@/ui'
import { payChoices, routeOf } from './pays'

/** Who pays for this agent's next sessions: the organization's budget, or the person's own plan. Saved per agent. */
export function WhoPays({ agent, provider, onRoute }: { agent: string; provider?: string | null; onRoute?(): void }) {
  const access = useAccess()
  const data = useQuery({ queryKey: ['agents-access'], queryFn: () => call('agents.access'), enabled: access.signedIn, retry: false }).data
  const found = data?.agents.find((one) => one.agent === agent)
  if (!data || !found) return null
  const choices = payChoices(found, data.plansAllowed, access.personal ? '' : access.orgName)
  const route = routeOf(provider) ?? found.route
  const now = choices.find((one) => one.route === route)
  return (
    <Menu>
      <MenuTrigger asChild>
        <button type="button" aria-label={`Billed to: ${now?.name ?? 'not set'}`} className="transition-state press mx-1 flex h-7 min-w-0 items-center gap-1.5 rounded-control px-1.5 text-sm text-foreground ring-1 ring-ring-control ring-inset hover:bg-hover active:bg-pressed data-[state=open]:bg-selected">
          <span className="fade-end flex-1 text-left">{now?.name ?? 'Select'}</span>
          <Icon icon={ChevronDown} size={12} className="text-faint" />
        </button>
      </MenuTrigger>
      <MenuContent className="w-72">
        {choices.map((choice) => (
          <MenuCheckItem key={choice.route} checked={choice.route === route} detail={choice.why} disabled={!!choice.why} onSelect={() => choice.route !== route && (onRoute?.(), void keepPayer(agent, choice.route))}>
            {choice.name}
          </MenuCheckItem>
        ))}
      </MenuContent>
    </Menu>
  )
}
