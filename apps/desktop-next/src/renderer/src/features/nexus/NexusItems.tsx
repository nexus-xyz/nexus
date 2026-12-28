import { Brain, Pause, Play, ShieldCheck } from 'lucide-react'
import { navigate } from '@/models/navigation'
import { askPauseNexus, resumeNexus, useNexusPaused } from '@/models/nexusState'
import { ContextMenuItem, MenuItem } from '@/ui'

/** What a right click and "…" offer for Nexus. It is the one bot that nobody renames or deletes. */
export function NexusItems({ context }: { context?: boolean }) {
  const paused = useNexusPaused()
  const Item = context ? ContextMenuItem : MenuItem
  return (
    <>
      {paused !== undefined && (
        <Item icon={paused ? Play : Pause} movesFocus={!paused} onSelect={() => (paused ? void resumeNexus() : askPauseNexus())}>
          {paused ? 'Resume' : 'Pause'}
        </Item>
      )}
      <Item icon={ShieldCheck} onSelect={() => navigate('settings', { section: 'assistant' })}>
        Permissions
      </Item>
      <Item icon={Brain} onSelect={() => navigate('settings', { section: 'memory' })}>
        Memory
      </Item>
    </>
  )
}
