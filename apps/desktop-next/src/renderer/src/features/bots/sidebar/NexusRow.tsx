import { Ellipsis, Pause } from 'lucide-react'
import { NexusItems } from '@/features/nexus'
import { navigate, useRoute } from '@/models/navigation'
import type { NexusStatus } from '@/models/nexusState'
import { ContextMenu, Icon, IconButton, ListRow, LogoMarkSmall, Menu, MenuContent, MenuTrigger, StatusMark } from '@/ui'
import { cn } from '@/lib/cn'
import { STATUS_WORDS } from '../rules/bots'

/** Nexus, the bot that everybody has. It opens its page, and nobody renames or deletes it. */
export function NexusRow({ status }: { status: NexusStatus }) {
  const picked = useRoute().name === 'nexus'
  return (
    <ContextMenu content={<NexusItems context />}>
      <div className="group/bot relative">
        <ListRow
          lead={<LogoMarkSmall className={cn('-mx-px size-[18px] shrink-0', picked ? 'text-foreground' : 'text-icon')} />}
          label="Nexus"
          selected={picked}
          aria-label={['Nexus', STATUS_WORDS[status]].filter(Boolean).join(', ')}
          onClick={() => navigate('nexus')}
          trailing={<span className="flex min-w-2.5 shrink-0 justify-end group-focus-within/bot:invisible group-hover/bot:invisible group-has-data-[state=open]/bot:invisible">{status === 'paused' ? <Icon icon={Pause} size={12} className="text-faint" /> : <StatusMark mark={status} />}</span>}
        />
        <div className="pointer-events-none absolute top-[5px] right-1 opacity-0 group-hover/bot:pointer-events-auto group-hover/bot:opacity-100 focus-within:pointer-events-auto focus-within:opacity-100 has-data-[state=open]:pointer-events-auto has-data-[state=open]:opacity-100">
          <Menu>
            <MenuTrigger asChild>
              <IconButton icon={Ellipsis} label="More for Nexus" tooltip={false} size="sm" />
            </MenuTrigger>
            <MenuContent>
              <NexusItems />
            </MenuContent>
          </Menu>
        </div>
      </div>
    </ContextMenu>
  )
}
