import type { ReactNode } from 'react'
import { useAllowDevice } from '@/models/allowDevice'
import { Button } from '@/ui'

/** One yes from the person before this device uses their plans, on Nexus's own page. `children` places the words and the button. Nothing when there is nothing to allow. */
export function AllowDevice({ children }: { children(words: { label: string; hint: string }, button: ReactNode): ReactNode }) {
  const open = useAllowDevice()
  if (!open) return null
  return children(
    { label: 'Allow this device in Nexus', hint: 'Once, in your browser, before this device can use your Claude and ChatGPT plans in the cloud.' },
    <Button size="sm" onClick={open}>
      Open Nexus
    </Button>,
  )
}
