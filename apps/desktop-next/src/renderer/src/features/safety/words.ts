import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { Outage } from './state'

export function offlineWords(where: SessionRow['where'] | undefined, outage: Outage) {
  if (outage === 'tab') return "Nexus can't open another connection for you right now. This page keeps trying. Closing other Nexus tabs helps."
  if (outage === 'some') return 'You have a lot open in Nexus. This page is catching up by itself. Closing other Nexus tabs helps.'
  if (outage === 'server') return where?.kind === 'cloud' ? "Can't reach Nexus. Your cloud session keeps running." : "Can't reach Nexus. Sessions on this computer still work."

  if (where?.kind === 'cloud') return "You're offline. Your cloud sessions keep running. Nexus reconnects when you're back."
  if (where?.name) return `You're offline. Sessions on ${where.name} keep running; this view reconnects when you're back.`
  return "You're offline. Sessions on this computer keep running; the rest reconnect when you're back."
}
