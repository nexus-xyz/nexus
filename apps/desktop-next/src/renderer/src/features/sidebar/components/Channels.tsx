import { ChannelActions, ChannelNav } from '@/features/channels'
import { RailList } from './RailList'

/** The Channels tab: people writing to each other. Channels, groups and direct messages, and nothing else. */
export function Channels() {
  return (
    <RailList title="Channels" actions={<ChannelActions />}>
      <ChannelNav />
    </RailList>
  )
}
