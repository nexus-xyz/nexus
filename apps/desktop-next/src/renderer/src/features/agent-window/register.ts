import { core, doWindowWork } from '@/services/core'
import { keptColours } from './keptColours'

// The page does an agent's window commands for the engine on this computer (docs/CORE-PROTOCOL.md, "Window commands").
// What answers them loads with the first one: it is no part of the first load.

doWindowWork((request) =>
  void import('./take').then(
    ({ takeWindowCommand }) => takeWindowCommand(request),
    () => void core('local').call('answerUiRequest', { request: request.id, error: 'failed: The Nexus window could not load what answers the command. Try again.' }).catch(() => {}),
  ),
)

// Colours an agent proposed and the person kept show in every window: what paints them loads when there are some, here
// or from another window. From then on it follows them itself.
const wear = () => void import('./preview').catch(() => {})
if (keptColours.getState().current) wear()
else {
  const stop = keptColours.subscribe(({ current }) => {
    if (!current) return
    stop()
    wear()
  })
}
