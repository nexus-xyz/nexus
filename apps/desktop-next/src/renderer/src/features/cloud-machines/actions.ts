import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import type { MachineChange } from '@shared/nexus-kit/protocol/types'
import { failed } from '@/models/notices'
import { core, newKey } from '@/services/core'
import { call } from '@/services/platform'
import { KEY, usePushed } from './machines'

// What the person does with a cloud machine. Not in the first load.

const change = (machine: string, change: MachineChange) => core('cloud').call('changeMachine', { machine, change, idempotencyKey: newKey() })
/** Keeps a machine awake for `minutes`, or until its session is archived. `null`: the person's settings decide again. */
export const keepAwake = (machine: string, hold: { minutes?: number } | null) => void change(machine, hold ? { kind: 'hold', ...hold } : { kind: 'release' }).catch(failed("Couldn't change how long the machine stays awake"))
export const putToSleep = (machine: string) => void change(machine, { kind: 'sleep' }).catch(failed("Couldn't put the machine to sleep"))

/** Wakes a machine or lets it sleep. `busy` until the server says how it went. */
export function useMachineAction() {
  const client = useQueryClient()
  const pushed = usePushed()
  const [state, setState] = useState<{ busy?: string; error?: string }>({})
  const act = async (action: 'wake' | 'sleep', machine: string) => {
    setState({ busy: machine })
    const sent = pushed ? change(machine, { kind: action }) : call(`cloud.${action}`, { machine })
    const error = await sent.then(
      () => undefined,
      (e: Error) => e.message,
    )
    if (!pushed) await client.invalidateQueries({ queryKey: KEY })
    setState({ error })
  }
  return { ...state, act }
}
