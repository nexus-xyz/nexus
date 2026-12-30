import { cn } from '@/lib/cn'
import { type Status, StatusMark } from '@/ui'
import type { AgentNode } from '../crewTree'
import { WORDS } from '../subsessions'

const MARK: Record<AgentNode['state'], Status> = { running: 'running', needs: 'you', failed: 'failed', completed: 'idle', stopped: 'idle' }
export const stateWord = (node: AgentNode) => (node.kind === 'lead' && node.state === 'completed' ? 'Idle' : (WORDS[node.state] ?? 'Running'))

export function AgentMark({ node }: { node: AgentNode }) {
  return <StatusMark mark={MARK[node.state]} />
}

export function AgentStatus({ node }: { node: AgentNode }) {
  return <span className={cn('shrink-0 text-xs', node.state === 'needs' ? 'text-waiting' : node.state === 'failed' ? 'text-destructive' : node.state === 'stopped' ? 'text-faint' : 'sr-only')}>{stateWord(node)}</span>
}
