import { ChevronDown, Cloud } from 'lucide-react'
import { useSignedIn } from '@/models/account'
import { useCloudOff } from '@/models/connection'
import { orgName, pickOrg, useOrgs } from '@/models/orgs'
import { cn } from '@/lib/cn'
import { Button, Icon, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'

/** That there are no sessions in the cloud yet, with the way to another organization of theirs. `line`: under a message
 *  box. `row`: below the sidebar's list. */
export function CloudNotYetSaid({ look }: { look: 'line' | 'row'; notYet: string }) {
  const here = useSignedIn()?.org
  const { data: orgs = [], switching } = useOrgs()
  const { org: refused, reads } = useCloudOff()
  // The sessions there show all the same: only a start is said to be missing.
  if (reads && look === 'row') return null
  const org = orgs.find(({ id }) => id === here)
  const others = switching && refused ? orgs.filter(({ id }) => id !== here) : []
  const row = look === 'row'
  return (
    <div role="status" className={cn('animate-fade flex text-sm text-muted-foreground', row ? 'mt-2 flex-col items-start gap-1.5 px-2 py-1' : 'mt-2 items-center gap-3 px-3')}>
      <span className="flex min-w-0 flex-1 items-start gap-2">
        <Icon icon={Cloud} className="mt-0.5 shrink-0 text-icon" />
        <span className="min-w-0 text-pretty">
          {reads ? "You can't start cloud sessions" : "Cloud sessions aren't available"} {refused ? `for ${org ? (org.personal ? 'your personal organization' : org.name) : 'this organization'}` : 'here'} yet.
        </span>
      </span>
      {others.length === 1 ? (
        <Button size="sm" className={cn(row && 'ml-6')} onClick={() => pickOrg(others[0]!.id)}>
          Switch to {orgName(others[0]!)}
        </Button>
      ) : (
        others.length > 1 && (
          <Menu>
            <MenuTrigger asChild>
              <Button size="sm" className={cn(row && 'ml-6')}>
                Switch organization
                <Icon icon={ChevronDown} size={14} />
              </Button>
            </MenuTrigger>
            <MenuContent align={row ? 'start' : 'end'}>
              {others.map((one) => (
                <MenuItem key={one.id} onSelect={() => pickOrg(one.id)}>
                  {orgName(one)}
                </MenuItem>
              ))}
            </MenuContent>
          </Menu>
        )
      )}
    </div>
  )
}
