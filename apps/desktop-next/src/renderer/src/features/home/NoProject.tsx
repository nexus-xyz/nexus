import { Cloud, Laptop } from 'lucide-react'
import { platform } from '@/services/platform'
import { Chip } from '@/features/composer'
import { useCloudNotYet } from '@/features/safety'
import { useNotAllowed } from '@/models/connection'
import { LOCAL, NEEDS_ACCOUNT, NotHere } from './Chips'
import { Icon, Menu, MenuCheckItem, MenuContent, MenuTrigger } from '@/ui'

export type NoProjectIn = 'here' | 'cloud'

/**
 * Where a session with no project runs: this computer's empty workspace or a machine of the cloud. Nexus is no place: the
 * person writes to it on its own page.
 */
export function NoProjectPlace({ place, without, onPick }: { place: NoProjectIn; without: boolean; onPick(place: NoProjectIn): void }) {
  const notYet = useCloudNotYet()
  const notAllowed = useNotAllowed()
  return (
    <Menu>
      <MenuTrigger asChild>
        <Chip icon={place === 'cloud' ? Cloud : Laptop}>{place === 'cloud' ? 'Cloud' : LOCAL}</Chip>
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
      </MenuContent>
    </Menu>
  )
}
