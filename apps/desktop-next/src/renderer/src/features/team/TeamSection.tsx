import { Info, Users } from 'lucide-react'
import { PersonAvatar } from '@/features/faces'
import { navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { setTeamOpen, useSettings } from '@/models/settings'
import { cn } from '@/lib/cn'
import { Chevron, Icon, IconButton, Popover, PopoverContent, PopoverTrigger } from '@/ui'
import type { Teammate } from '@shared/rest/team'
import { useTeam } from './presence'
import { useWatching } from './watching'
import { doing, nameOf, ownStatus, SHOWN, split } from './words'

const SHARING = "Teammates see if you're online, your session activity and how many agents you run. Page titles only show to people with access to the page."
const quiet = 'py-1.5 pr-2 pl-8 text-xs text-faint'
const link = 'transition-state ml-7.5 w-fit rounded-sm px-0.5 text-left text-xs text-faint hover:text-foreground hover:underline'

/** The team at the foot of the sidebar, once turned on in Appearance. */
export function TeamSection() {
  const shown = useSettings((s) => s.team)
  const open = useSettings((s) => s.teamOpen)
  const { account, data, error, isPending } = useTeam()
  const watching = useWatching()
  if (!shown || !account) return null
  const { own, others } = split(data?.members ?? [], account.email)
  const me = own && data ? { ...own, online: own.online && data.showOnline } : undefined
  const all = me ? [me, ...others] : others
  const online = all.filter((member) => member.online).length
  return (
    <section aria-label="Team" className="scroll-y flex max-h-[40%] shrink-0 flex-col px-2 py-1.5">
      <div className="flex h-row shrink-0 items-center gap-0.5">
        <button type="button" aria-expanded={open} onClick={() => setTeamOpen(!open)} className="transition-state flex h-full min-w-0 flex-1 items-center gap-2 rounded-control px-2 text-left text-row font-medium text-foreground hover:bg-hover active:bg-pressed">
          <Icon icon={Users} size={18} className="-mx-px text-icon" />
          <span className="flex-1">Team</span>
          {online > 0 && <span className="text-xs font-normal text-faint">{online} online</span>}
          <Chevron open={open} className="-mr-0.5 -ml-1 text-faint" />
        </button>
        <Popover>
          <PopoverTrigger asChild>
            <IconButton icon={Info} label="What teammates see" tooltip={false} size="sm" />
          </PopoverTrigger>
          <PopoverContent aria-label="What teammates see" side="top">{SHARING}</PopoverContent>
        </Popover>
      </div>
      {open && (
        <>
          {!data && <p className={quiet}>{isPending ? 'Loading team…' : /not.found|404|403/i.test(error?.message ?? '') ? "Team activity isn't available on this Nexus server yet." : "Couldn't load team activity. Trying again…"}</p>}
          {data && error && <p className={quiet}>Couldn&apos;t refresh team activity. Trying again…</p>}
          {data && all.length === 0 && <p className={quiet}>No team activity yet.</p>}
          <ul>
            {all.slice(0, SHOWN).map((member) => (
              <Row key={member.id} member={member} status={member === me ? ownStatus(member.online, data!.showOnline) : doing(member)} you={member === me} watch={watching && member !== me} />
            ))}
          </ul>
          {watching && (
            <button type="button" className={link} onClick={() => openOverlay('team-sessions', {})}>
              Team sessions
            </button>
          )}
          {all.length > SHOWN && (
            <button type="button" className={link} onClick={() => navigate('settings', { section: 'members' })}>
              View all {all.length}
            </button>
          )}
          {data && (
            <button type="button" className={cn(link, 'mt-1.5 mb-1')} onClick={() => navigate('settings', { section: 'privacy', row: 'show-online' })}>
              {data.showOnline ? 'Your activity is visible · Manage' : 'Your activity is hidden · Manage'}
            </button>
          )}
        </>
      )}
    </section>
  )
}

function Row({ member, status, you, watch }: { member: Teammate; status?: string; you: boolean; watch: boolean }) {
  const name = nameOf(member)
  const Line = watch ? 'button' : 'div'
  return (
    <li>
    <Line
      {...(watch && { type: 'button', onClick: () => openOverlay('team-sessions', { person: member.id }) })}
      className={cn('flex min-h-8 w-full items-center gap-2 rounded-control px-2 text-left text-sm', watch && 'transition-state hover:bg-hover', member.online ? 'text-foreground' : 'text-faint')}
    >
      <PersonAvatar person={member.id} name={name} size={20} className={cn('bg-selected!', !member.online && 'opacity-55')} />
      <span className="flex min-w-0 flex-1 flex-col py-0.5 leading-tight">
        <span className="flex min-w-0 items-baseline gap-1.5">
          <span className="truncate">{name}</span>
          {you && <span className="text-xs text-faint">you</span>}
        </span>
        {status && <span className="truncate text-xs text-faint">{status}</span>}
      </span>
    </Line>
    </li>
  )
}
