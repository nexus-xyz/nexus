import { HatGlasses } from 'lucide-react'
import { navigate, useRoute } from '@/models/navigation'
import { ListRow } from '@/ui'
import { chatOpen, useChat } from './cloudChat'
import { SAYS } from './rules'

/** The open incognito chat, at the top of the sidebar's list. It is there only while the chat is. */
export function GhostRow() {
  const open = useChat(chatOpen)
  const here = useRoute().name === 'incognito'
  if (!open) return null
  return (
    <div className="rounded-control outline-1 -outline-offset-1 outline-ring-field outline-dashed">
      <ListRow icon={HatGlasses} label={SAYS.title} selected={here} onClick={() => navigate('incognito', {})} />
    </div>
  )
}
