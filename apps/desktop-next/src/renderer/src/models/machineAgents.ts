import { useEffect, useState, useSyncExternalStore } from 'react'
import type { AgentStatus } from '@shared/nexus-kit/protocol/types'
import { core } from '@/services/core'
import { ask } from './change'
import { failed } from './notices'

// The coding agents of a cloud machine, as its own engine tells of them. For the one sign-in that no computer can do for
// it: ChatGPT, with a code.

const onStatus = (changed: () => void) => core('cloud').statusChanges(changed)
/** Undefined: not connected yet. */
const offers = () => core('cloud').hello()?.features?.includes('agentAccounts')

/** Undefined: the machine did not say yet. `old`: this server or the machine cannot say. */
export function useMachineAgent(machine: string, agent: string): { status?: AgentStatus; old?: true } {
  const [status, setStatus] = useState<AgentStatus>()
  const [lacks, setLacks] = useState(false)
  const offered = useSyncExternalStore(onStatus, offers)
  useEffect(() => {
    if (!offered) return
    const watch = core('cloud').watchAgents({ machine }, (item) => {
      if (item.kind === 'push') setStatus(item.push.agents.find((one) => one.agent === agent))
      // The machine itself does not know the call: nothing will ever come.
      else if (item.kind === 'ended' && item.error.code === 'unknown_call') setLacks(true)
    })
    return () => watch.end()
  }, [offered, machine, agent])
  return { status, ...((offered === false || lacks) && { old: true }) }
}
export const signInOn = (machine: string, agent: string) => void ask('cloud', 'signInAgent', { machine, agent, mode: 'deviceCode' }).catch(failed("Couldn't start the sign-in"))
export const stopSignInOn = (machine: string, signIn: string) => void ask('cloud', 'continueAgentSignIn', { machine, signIn, step: { kind: 'cancel' } }).catch(failed("Couldn't stop the sign-in"))
