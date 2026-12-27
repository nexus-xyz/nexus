import { Cloud, Laptop } from 'lucide-react'
import { platform } from '@/services/platform'
import { Chip } from '@/features/composer'
import { useCloudNotYet } from '@/features/safety'
import { useNotAllowed } from '@/models/connection'
import { LOCAL, NEEDS_ACCOUNT, NotHere } from './Chips'
import { AgentMark, Icon, Menu, MenuCheckItem, MenuContent, MenuTrigger } from '@/ui'

export type NoProjectIn = 'here' | 'cloud' | 'nexus'

/**
 * Where a session with no project runs: this computer's empty workspace, a machine of the cloud, or with Nexus, the
 * person's own agent, which needs no machine. `nexus`: it is there to pick.
 */
export function NoProjectPlace({ place, nexus, without, onPick }: { place: NoProjectIn; nexus: boolean; without: boolean; onPick(place: NoProjectIn): void }) {
  const notYet = useCloudNotYet()
  const notAllowed = useNotAllowed()
  return (
    <Menu>
      <MenuTrigger asChild>
        {place === 'nexus' ? <Chip mark={<AgentMark of="nexus" size={14} />}>Nexus</Chip> : <Chip icon={place === 'cloud' ? Cloud : Laptop}>{place === 'cloud' ? 'Cloud' : LOCAL}</Chip>}
      </MenuTrigger>
      <MenuContent className="w-80">
        {platform().has.localEngine && (
          <MenuCheckItem checked={place === 'here'} mark={<Icon icon={Laptop} />} detail="On this computer. Stops when it sleeps" onSelect={() => onPick('here')}>
            {LOCAL}
          </MenuCheckItem>
        )}
        {notAllowed && <NotHere />}
        <MenuCheckItem checked={place === 'cloud'} mark={<Icon icon={Cloud} />} detail={without ? NEEDS_ACCOUNT : (notYet ?? 'Keeps running when you close your laptop')} onSelect={() => onPick('cloud')}>
          Cloud
        </MenuCheckItem>
        {nexus && (
          <MenuCheckItem checked={place === 'nexus'} mark={<AgentMark of="nexus" size={14} />} detail="Your own agent, for your email, calendar and other connectors" onSelect={() => onPick('nexus')}>
            Nexus
          </MenuCheckItem>
        )}
      </MenuContent>
    </Menu>
  )
}
