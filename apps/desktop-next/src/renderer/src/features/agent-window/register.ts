import { core, doWindowWork } from '@/services/core'
import { useKeptColours } from './keptColours'

// The page does an agent's window commands for the engine on this computer (docs/CORE-PROTOCOL.md, "Window commands").
// What answers them loads with the first one: it is no part of the first load.

doWindowWork((request) =>
  void import('./take').then(
    ({ takeWindowCommand }) => takeWindowCommand(request),
    () => void core('local').call('answerUiRequest', { request: request.id, error: 'failed: The Nexus window could not load what answers the command. Try again.' }).catch(() => {}),
  ),
)

// Colours an agent proposed and the person kept show in every open window: what paints them loads when another window
// says there are some (./keptColours.ts). From then on it follows them itself.
const stop = useKeptColours.subscribe(({ current }) => {
  if (!current) return
  stop()
  void import('./preview').catch(() => {})
})
