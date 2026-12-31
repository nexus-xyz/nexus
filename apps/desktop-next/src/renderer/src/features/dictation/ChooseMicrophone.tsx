import { Mic } from 'lucide-react'
import { useState } from 'react'
import { Chip } from '@/features/composer'
import { useSignedIn } from '@/models/account'
import { useMicrophone } from '@/models/microphone'
import { Menu, MenuTrigger } from '@/ui'
import { Microphones } from './Microphones'

/** The list of microphones on a phone, where the message box has no room for a button of its own. */
export function ChooseMicrophone() {
  const [open, setOpen] = useState(false)
  const chosen = useMicrophone((s) => s.chosen)
  if (!useSignedIn()) return null
  return (
    <Menu open={open} onOpenChange={setOpen}>
      <MenuTrigger asChild>
        <Chip icon={Mic}>{chosen?.name ?? 'Microphone'}</Chip>
      </MenuTrigger>
      {open && <Microphones />}
    </Menu>
  )
}
