import { Ellipsis, Pause } from 'lucide-react'
import { NexusItems } from '@/features/nexus'
import { navigate, useRoute } from '@/models/navigation'
import { type NexusStatus, useNexusStatus } from '@/models/nexusState'
import { toggleGroup, useSidebar } from '@/models/sessions'
import { Chevron, ContextMenu, Icon, IconButton, ListRow, LogoMarkSmall, Menu, MenuContent, MenuTrigger, smallHit, StatusMark } from '@/ui'
import { cn } from '@/lib/cn'
import { STATUS_WORDS } from '../rules/bots'

/** Nexus, the bot that everybody has. It opens its page, and nobody renames or deletes it. */
export function NexusRow({ status }: { status: NexusStatus }) {
  const picked = useRoute().name === 'nexus'
  const chats = useSidebar((s) => s.rail.work.apart)
  // With its sessions open under it, each says how it is. Folded, the row says what asks the most of them.
  const mark = status === 'paused' || !chats ? status : (chats.folded && chats.mark) || 'idle'
  // In words where it is one of the row's own states. An unread answer is the dot alone, as on a folded project.
  const words = mark === 'paused' || mark === 'running' || mark === 'you' ? STATUS_WORDS[mark] : ''
  return (
    <ContextMenu content={<NexusItems context />}>
      <div className="group/bot relative">
        <ListRow
          lead={<LogoMarkSmall className={cn('-mx-px size-[18px] shrink-0', picked ? 'text-foreground' : 'text-icon')} />}
          className="finger:pr-11"
          label="Nexus"
          selected={picked}
          aria-label={['Nexus', words].filter(Boolean).join(', ')}
          onClick={() => navigate('nexus')}
          trailing={
            <>
              {chats && <span className="w-4 shrink-0 finger:w-6" />}
              <span className="flex min-w-2.5 shrink-0 justify-end group-focus-within/bot:invisible group-hover/bot:invisible group-has-data-[state=open]/bot:invisible finger:visible!">{mark === 'paused' ? <Icon icon={Pause} size={12} className="text-faint" /> : <StatusMark mark={mark} />}</span>
            </>
          }
        />
        {chats && (
          <button
            type="button"
            aria-label={chats.folded ? 'Show sessions with Nexus' : 'Hide sessions with Nexus'}
            aria-expanded={!chats.folded}
            onClick={() => toggleGroup(chats.key)}
            className={cn('transition-state touch absolute top-[5px] right-6.5 finger:inset-y-0 finger:right-11 finger:my-auto finger:opacity-100 flex items-center justify-center text-faint opacity-0 group-focus-within/bot:opacity-100 group-hover/bot:opacity-100 hover:bg-hover', smallHit)}
          >
            <Chevron open={!chats.folded} />
          </button>
        )}
        <div className="pointer-events-none absolute top-[5px] right-1 opacity-0 finger:pointer-events-auto finger:inset-y-0 finger:right-1.5 finger:flex finger:items-center finger:opacity-100 group-hover/bot:pointer-events-auto group-hover/bot:opacity-100 focus-within:pointer-events-auto focus-within:opacity-100 has-data-[state=open]:pointer-events-auto has-data-[state=open]:opacity-100">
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

/** The row where the group of bots is not on screen: over what a search found with Nexus. */
export const NexusFound = () => <NexusRow status={useNexusStatus()} />
